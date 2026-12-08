//! Administrator elevation detection and UAC self-elevation helpers.
//!
//! Like macOS Migration Assistant, a full Windows restore works best when
//! authorized once up front: `winget import` can otherwise prompt via UAC on
//! every machine-wide installer. Everything here drives standard Windows tools
//! through [`CommandRunner`] so it stays locale-independent and unit-testable.

use std::ffi::OsString;
use std::path::Path;

use crate::error::{Result, ResultExt as _};
use crate::process::CommandRunner;

/// Checks whether the current process holds an elevated Administrator token.
///
/// Uses `net session`, which exits with status `0` on every Windows release and
/// display language if and only if the caller is elevated. No localized output
/// prose is inspected.
#[must_use]
pub fn is_elevated(runner: &dyn CommandRunner) -> bool {
    runner
        .run("net", &[OsString::from("session")])
        .is_ok_and(|output| output.success())
}

/// Relaunches `executable` with `args` through a single Windows UAC prompt,
/// waiting for the elevated child process to finish and returning its exit code.
///
/// Uses PowerShell's `Start-Process -Verb RunAs -PassThru -Wait` so the caller's
/// terminal blocks until the elevated migration finishes and propagates its
/// status code.
///
/// # Errors
///
/// Returns a [`crate::Error`] if PowerShell cannot be launched, if the user
/// declines the UAC prompt (`Start-Process` exits non-zero), or if the elevated
/// child exits with a non-zero status.
pub fn relaunch_elevated(
    runner: &dyn CommandRunner,
    executable: &Path,
    args: &[OsString],
) -> Result<()> {
    let script = build_powershell_relaunch_script(executable, args);

    runner
        .run(
            "powershell.exe",
            &[
                OsString::from("-NoProfile"),
                OsString::from("-NonInteractive"),
                OsString::from("-Command"),
                OsString::from(script),
            ],
        )
        .context("failed to request Administrator elevation via UAC")?
        .ensure_success()
        .context("Administrator elevation was declined or the elevated command failed")?;

    Ok(())
}

/// Builds a PowerShell one-liner that invokes `Start-Process -Verb RunAs` with
/// safely quoted Windows command-line arguments.
fn build_powershell_relaunch_script(executable: &Path, args: &[OsString]) -> String {
    let exe_literal = ps_single_quoted(&executable.to_string_lossy());

    if args.is_empty() {
        return format!(
            "$p = Start-Process -FilePath {exe_literal} -Verb RunAs -PassThru -Wait; exit $p.ExitCode"
        );
    }

    let joined_args = args
        .iter()
        .map(|arg| quote_windows_arg(&arg.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(" ");
    let args_literal = ps_single_quoted(&joined_args);

    format!(
        "$p = Start-Process -FilePath {exe_literal} -ArgumentList {args_literal} -Verb RunAs -PassThru -Wait; \
         if ($null -eq $p) {{ exit 1 }}; exit $p.ExitCode"
    )
}

/// Wraps a string in PowerShell single quotes, escaping embedded `'` as `''`.
///
/// Single-quoted strings in PowerShell perform zero variable (`$`) or subexpression
/// expansion, preventing injection from arbitrary file paths.
fn ps_single_quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Quotes a single argument for Windows `CreateProcessW` / `CommandLineToArgvW`
/// when passed as a combined `-ArgumentList` string to `Start-Process`.
fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }

    let mut quoted = String::with_capacity(arg.len() + 2);
    quoted.push('"');
    let mut backslashes = 0usize;

    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..=(backslashes * 2) {
                quoted.push('\\');
            }
            quoted.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                quoted.push('\\');
            }
            quoted.push(ch);
            backslashes = 0;
        }
    }

    for _ in 0..(backslashes * 2) {
        quoted.push('\\');
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::path::PathBuf;

    use crate::error::Error;
    use crate::process::testing::FakeRunner;

    #[test]
    fn detects_an_elevated_session_when_net_session_succeeds() {
        let runner = FakeRunner::new().ok("There are no entries in the list.");

        assert!(is_elevated(&runner));
        assert_eq!(runner.command_lines(), vec!["net session"]);
    }

    #[test]
    fn detects_a_standard_user_session_when_net_session_fails() {
        let runner = FakeRunner::new().fail(2, "System error 5 has occurred. Access is denied.");

        assert!(!is_elevated(&runner));
    }

    #[test]
    fn relaunch_elevated_quotes_paths_with_spaces_and_apostrophes() {
        let runner = FakeRunner::new().ok("");
        let exe = PathBuf::from(r"C:\Program Files\Lemmigrate\lemmigrate.exe");
        let args = vec![
            OsString::from("restore"),
            OsString::from("--in"),
            OsString::from(r"D:\Zia's Backup\002. NGULIah\backup.lmg"),
        ];

        relaunch_elevated(&runner, &exe, &args).unwrap();

        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].program, "powershell.exe");
        let script = &calls[0].args[3];
        assert!(
            script.contains(r"'C:\Program Files\Lemmigrate\lemmigrate.exe'"),
            "unexpected script: {script}"
        );
        assert!(
            script.contains(r#"restore --in "D:\Zia''s Backup\002. NGULIah\backup.lmg""#),
            "unexpected script: {script}"
        );
    }

    #[test]
    fn relaunch_elevated_surfaces_a_declined_uac_prompt() {
        let runner = FakeRunner::new().fail(1, "The operation was canceled by the user.");
        let exe = PathBuf::from("lemmigrate.exe");

        let err = relaunch_elevated(&runner, &exe, &[OsString::from("restore")]).unwrap_err();

        assert!(matches!(err.root(), Error::CommandFailed { .. }));
        assert!(
            err.display_chain().contains("canceled by the user"),
            "unexpected chain: {}",
            err.display_chain()
        );
    }

    #[test]
    fn windows_argument_quoting_preserves_trailing_backslashes_and_quotes() {
        assert_eq!(quote_windows_arg("restore"), "restore");
        assert_eq!(quote_windows_arg(""), "\"\"");
        assert_eq!(
            quote_windows_arg(r"C:\Users\My Folder\"),
            r#""C:\Users\My Folder\\""#
        );
        assert_eq!(quote_windows_arg(r#"say "hi""#), r#""say \"hi\"""#);
    }
}
