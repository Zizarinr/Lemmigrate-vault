//! Real-time command and milestone log streaming for the in-app terminal drawer.

use std::ffi::OsString;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;

use lemmigrate_core::error::Result;
use lemmigrate_core::process::{CommandOutput, CommandRunner, SystemRunner};

/// Severity or origin category of a terminal log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    /// External OS command invocation (`$ reg query ...`, `$ winget ...`).
    Cmd,
    /// Pipeline milestone or informational status (`[init]`, `[lan]`, `[sha256]`).
    Info,
    /// Successful completion milestone (`[ok]`).
    Ok,
    /// Non-zero command status or non-fatal advisory (`[warn]`).
    Warn,
    /// Fatal command launch or pipeline error (`[error]`).
    Err,
}

/// One line streamed to the frontend live terminal drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLogEntry {
    /// Unix epoch timestamp in milliseconds for local clock formatting in the UI.
    pub timestamp_ms: u64,
    /// Visual category of this log line.
    pub kind: LogKind,
    /// Human-readable command line or milestone message.
    pub message: String,
}

impl TerminalLogEntry {
    /// Creates a timestamped log entry using the current system clock.
    #[must_use]
    pub fn new(kind: LogKind, message: impl Into<String>) -> Self {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let timestamp_ms = u64::try_from(millis).unwrap_or(u64::MAX);
        Self {
            timestamp_ms,
            kind,
            message: message.into(),
        }
    }
}

/// Sends a single [`TerminalLogEntry`] over an active Tauri IPC [`Channel`].
pub fn send_log(channel: &Channel<TerminalLogEntry>, kind: LogKind, message: impl Into<String>) {
    let _ = channel.send(TerminalLogEntry::new(kind, message));
}

/// [`CommandRunner`] decorator that mirrors every external command execution to
/// an event sink before delegating to an inner runner.
pub struct LoggingRunner<R, F> {
    inner: R,
    emit: F,
}

impl<R, F> LoggingRunner<R, F>
where
    R: CommandRunner,
    F: Fn(TerminalLogEntry),
{
    /// Wraps `inner` and forwards every executed command to `emit`.
    #[must_use]
    pub const fn new(inner: R, emit: F) -> Self {
        Self { inner, emit }
    }
}

/// Builds a [`LoggingRunner`] backed by [`SystemRunner`] that streams entries
/// over a Tauri IPC [`Channel`].
#[must_use]
pub fn channel_runner(
    channel: &Channel<TerminalLogEntry>,
) -> LoggingRunner<SystemRunner, impl Fn(TerminalLogEntry) + '_> {
    LoggingRunner::new(SystemRunner, move |entry| {
        let _ = channel.send(entry);
    })
}

impl<R, F> CommandRunner for LoggingRunner<R, F>
where
    R: CommandRunner,
    F: Fn(TerminalLogEntry),
{
    fn run(&self, program: &str, args: &[OsString]) -> Result<CommandOutput> {
        let formatted = format_command_line(program, args);
        (self.emit)(TerminalLogEntry::new(
            LogKind::Cmd,
            format!("$ {formatted}"),
        ));

        match self.inner.run(program, args) {
            Ok(output) => {
                if !output.success() {
                    if is_privilege_probe(program, args) {
                        (self.emit)(TerminalLogEntry::new(
                            LogKind::Info,
                            "[uac] running with standard user token",
                        ));
                    } else {
                        let code = output
                            .status
                            .map_or_else(|| "signal".to_string(), |c| c.to_string());
                        (self.emit)(TerminalLogEntry::new(
                            LogKind::Warn,
                            format!("[warn] {program} exited with status {code}"),
                        ));
                    }
                }
                Ok(output)
            }
            Err(err) => {
                (self.emit)(TerminalLogEntry::new(
                    LogKind::Err,
                    format!("[error] {program}: {err}"),
                ));
                Err(err)
            }
        }
    }
}

fn is_privilege_probe(program: &str, args: &[OsString]) -> bool {
    program.eq_ignore_ascii_case("net")
        && args
            .first()
            .is_some_and(|arg| arg.to_string_lossy().eq_ignore_ascii_case("session"))
}

/// Formats `program` and `args` as a readable shell line, quoting arguments
/// with spaces and abbreviating long inline `PowerShell` P/Invoke snippets.
#[must_use]
pub fn format_command_line(program: &str, args: &[OsString]) -> String {
    let is_powershell = program.eq_ignore_ascii_case("powershell.exe")
        || program.eq_ignore_ascii_case("powershell");
    let mut line = String::from(program);

    for arg in args {
        line.push(' ');
        let text = arg.to_string_lossy();
        if is_powershell && text.contains("SystemParametersInfo") {
            line.push_str("\"[Win32::SystemParametersInfo SPI_SETDESKWALLPAPER]\"");
        } else if text.is_empty() || text.chars().any(|ch| ch.is_whitespace() || ch == '"') {
            line.push('"');
            line.push_str(&text.replace('"', "\\\""));
            line.push('"');
        } else {
            line.push_str(&text);
        }
    }

    line
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct StubRunner {
        status: Option<i32>,
    }

    impl CommandRunner for StubRunner {
        fn run(&self, program: &str, _args: &[OsString]) -> Result<CommandOutput> {
            Ok(CommandOutput {
                program: program.to_string(),
                status: self.status,
                stdout: String::new(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn format_command_line_should_quote_arguments_containing_spaces() {
        let args = [
            OsString::from("query"),
            OsString::from(
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
            ),
        ];
        let rendered = format_command_line("reg", &args);
        assert_eq!(
            rendered,
            r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders""#
        );
    }

    #[test]
    fn format_command_line_should_abbreviate_wallpaper_pinvoke_script() {
        let args = [
            OsString::from("-NoProfile"),
            OsString::from("-Command"),
            OsString::from("Add-Type ... SystemParametersInfo(0x0014, 0, 'C:\\wall.jpg', 0x03)"),
        ];
        let rendered = format_command_line("powershell.exe", &args);
        assert_eq!(
            rendered,
            r#"powershell.exe -NoProfile -Command "[Win32::SystemParametersInfo SPI_SETDESKWALLPAPER]""#
        );
    }

    #[test]
    fn logging_runner_should_treat_non_admin_net_session_as_info() {
        let events = RefCell::new(Vec::new());
        let runner = LoggingRunner::new(StubRunner { status: Some(2) }, |entry| {
            events.borrow_mut().push(entry);
        });

        let output = runner
            .run("net", &[OsString::from("session")])
            .expect("stub command succeeds");
        assert_eq!(output.status, Some(2));

        let logged = events.into_inner();
        assert_eq!(logged.len(), 2);
        assert_eq!(logged[0].kind, LogKind::Cmd);
        assert_eq!(logged[0].message, "$ net session");
        assert_eq!(logged[1].kind, LogKind::Info);
    }

    #[test]
    fn logging_runner_should_emit_warning_on_non_zero_tool_exit() {
        let events = RefCell::new(Vec::new());
        let runner = LoggingRunner::new(StubRunner { status: Some(1) }, |entry| {
            events.borrow_mut().push(entry);
        });

        let _ = runner
            .run("winget", &[OsString::from("--version")])
            .expect("stub command returns output");

        let logged = events.into_inner();
        assert_eq!(logged.len(), 2);
        assert_eq!(logged[1].kind, LogKind::Warn);
    }
}
