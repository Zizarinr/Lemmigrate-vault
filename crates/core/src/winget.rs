//! Wrapper around the `winget` CLI (SPEC.md §6).
//!
//! Capture shells out to `winget export`; restore feeds the same file back
//! through `winget import`. The exported JSON is also parsed here so
//! `restore --dry-run` can list the packages it would install without touching
//! the machine.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, ResultExt as _};
use crate::process::CommandRunner;

/// The executable we drive.
const PROGRAM: &str = "winget";

/// Where the export lands inside a `.lmg` archive (SPEC.md §4).
pub const ARCHIVE_PATH: &str = "apps/winget.json";

/// A single package in a `winget export` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Package {
    /// Canonical `winget` or `msstore` package identifier (e.g. `"Git.Git"`).
    pub package_identifier: String,
    /// Pinned version, when the export recorded one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// One source block (`winget`, `msstore`, ...) of a `winget export` file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Source {
    /// Packages exported from this source catalogue.
    #[serde(default)]
    pub packages: Vec<Package>,
}

/// Parsed `apps/winget.json`.
///
/// Only the fields Lemmigrate needs are modelled; everything else in the file
/// (`$schema`, `CreationDate`, `SourceDetails`, ...) is ignored on read.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Export {
    /// Package sources recorded by `winget export`.
    #[serde(default)]
    pub sources: Vec<Source>,
}

impl Export {
    /// Every package across every source, in file order.
    pub fn packages(&self) -> impl Iterator<Item = &Package> {
        self.sources
            .iter()
            .flat_map(|source| source.packages.iter())
    }

    /// Package identifiers, for `--dry-run` and `inspect` output.
    #[must_use]
    pub fn package_ids(&self) -> Vec<&str> {
        self.packages()
            .map(|package| package.package_identifier.as_str())
            .collect()
    }

    /// Total number of packages recorded.
    #[must_use]
    pub fn package_count(&self) -> usize {
        self.packages().count()
    }
}

/// Reports whether `winget` can be invoked on this machine.
///
/// Never fails: a missing executable is simply "not available".
#[must_use]
pub fn is_available(runner: &dyn CommandRunner) -> bool {
    runner
        .run(PROGRAM, &[OsString::from("--version")])
        .is_ok_and(|output| output.success())
}

/// Runs `winget export -o <out_path> --accept-source-agreements`.
///
/// Creates the parent directory first and fails if `winget` reported success
/// but wrote nothing, which would otherwise produce a silently empty archive.
///
/// # Errors
///
/// Returns an error if creating the parent directory fails, if `winget` fails to
/// launch or exits non-zero, or if `out_path` does not exist afterwards.
pub fn export(runner: &dyn CommandRunner, out_path: &Path) -> Result<()> {
    run_export(runner, out_path).context("failed to export the installed app list")
}

fn run_export(runner: &dyn CommandRunner, out_path: &Path) -> Result<()> {
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create `{}`", parent.display()))?;
    }

    runner
        .run(
            PROGRAM,
            &[
                OsString::from("export"),
                OsString::from("-o"),
                out_path.as_os_str().to_os_string(),
                OsString::from("--accept-source-agreements"),
            ],
        )?
        .ensure_success()?;

    if !out_path.is_file() {
        return Err(Error::MissingCommandOutput {
            command: "winget export",
            path: out_path.to_path_buf(),
        });
    }

    Ok(())
}

/// Runs `winget import -i <path>` with every prompt pre-accepted.
///
/// `--ignore-unavailable` keeps a restore going when a package has since been
/// delisted, instead of aborting the whole migration.
///
/// # Errors
///
/// Returns [`Error::MissingFile`] if `path` does not exist, or an error if
/// `winget` fails to launch or exits with a non-zero status.
pub fn import(runner: &dyn CommandRunner, path: &Path) -> Result<()> {
    run_import(runner, path)
        .with_context(|| format!("failed to import the app list from `{}`", path.display()))
}

fn run_import(runner: &dyn CommandRunner, path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(Error::MissingFile {
            message: "no app list to import at".to_string(),
            path: path.to_path_buf(),
        });
    }

    runner
        .run(
            PROGRAM,
            &[
                OsString::from("import"),
                OsString::from("-i"),
                path.as_os_str().to_os_string(),
                OsString::from("--accept-source-agreements"),
                OsString::from("--accept-package-agreements"),
                OsString::from("--ignore-unavailable"),
            ],
        )?
        .ensure_success()?;

    Ok(())
}

/// Parses the JSON contents of a `winget export` file.
///
/// # Errors
///
/// Returns an error if `json` is not valid `winget export` JSON.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::winget::parse_export;
///
/// let export = parse_export(
///     r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Git.Git"}]}]}"#
/// ).unwrap();
/// assert_eq!(export.package_ids(), vec!["Git.Git"]);
/// ```
pub fn parse_export(json: &str) -> Result<Export> {
    serde_json::from_str(json).context("failed to parse the winget export file")
}

/// Reads and parses a `winget export` file from disk.
///
/// # Errors
///
/// Returns an error if `path` cannot be read or contains malformed JSON.
pub fn read_export(path: &Path) -> Result<Export> {
    let json =
        fs::read_to_string(path).with_context(|| format!("failed to read `{}`", path.display()))?;

    parse_export(&json).with_context(|| format!("invalid winget export at `{}`", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::process::testing::FakeRunner;

    /// Renders the whole context chain, the way the CLI reports it.
    fn chain(error: &Error) -> String {
        error.display_chain()
    }

    /// Trimmed-down but structurally faithful `winget export` output.
    const SAMPLE_EXPORT: &str = r#"{
        "$schema": "https://aka.ms/winget-packages.schema.2.0.json",
        "CreationDate": "2026-12-08T10:00:00.000-00:00",
        "Sources": [
            {
                "Packages": [
                    { "PackageIdentifier": "Mozilla.Firefox" },
                    { "PackageIdentifier": "Git.Git", "Version": "2.47.0" }
                ],
                "SourceDetails": {
                    "Argument": "https://cdn.winget.microsoft.com/cache",
                    "Identifier": "Microsoft.Winget.Source_8wekyb3d8bbwe",
                    "Name": "winget",
                    "Type": "Microsoft.PreIndexed.Package"
                }
            },
            {
                "Packages": [ { "PackageIdentifier": "9WZDNCRFJ3PZ" } ],
                "SourceDetails": { "Name": "msstore" }
            }
        ],
        "WinGetVersion": "1.9.25180"
    }"#;

    #[test]
    fn detects_an_available_winget() {
        let runner = FakeRunner::new().ok("v1.9.25180");

        assert!(is_available(&runner));
        assert_eq!(runner.command_lines(), vec!["winget --version"]);
    }

    #[test]
    fn detects_a_missing_winget() {
        assert!(!is_available(
            &FakeRunner::new().fail(9009, "not recognized")
        ));
    }

    #[test]
    fn export_builds_the_documented_command_line() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("apps").join("winget.json");

        // The fake runner cannot write the file winget would produce, so stand
        // in for it once the directory has been created by `export`.
        let runner = FakeRunner::new().ok("");
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(&out, SAMPLE_EXPORT).unwrap();

        export(&runner, &out).unwrap();

        assert_eq!(
            runner.command_lines(),
            vec![format!(
                "winget export -o {} --accept-source-agreements",
                out.display()
            )]
        );
    }

    #[test]
    fn export_creates_the_parent_directory() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("apps").join("winget.json");

        // Fails because nothing wrote the file, but the directory must exist.
        let _ = export(&FakeRunner::new().ok(""), &out);

        assert!(out.parent().unwrap().is_dir());
    }

    #[test]
    fn export_rejects_a_failing_winget() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("winget.json");

        let error = chain(
            &export(
                &FakeRunner::new().fail(1, "source agreement declined"),
                &out,
            )
            .unwrap_err(),
        );

        // The stage context must survive alongside winget's own message.
        assert!(
            error.contains("failed to export the installed app list"),
            "unexpected error: {error}"
        );
        assert!(
            error.contains("source agreement declined"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn export_rejects_a_silent_winget_that_wrote_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("winget.json");

        let err = export(&FakeRunner::new().ok(""), &out).unwrap_err();
        assert!(matches!(err.root(), Error::MissingCommandOutput { .. }));

        let error = chain(&err);
        assert!(error.contains("did not write"), "unexpected error: {error}");
    }

    #[test]
    fn import_builds_the_documented_command_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("winget.json");
        fs::write(&path, SAMPLE_EXPORT).unwrap();

        let runner = FakeRunner::new().ok("");
        import(&runner, &path).unwrap();

        assert_eq!(
            runner.command_lines(),
            vec![format!(
                "winget import -i {} --accept-source-agreements --accept-package-agreements --ignore-unavailable",
                path.display()
            )]
        );
    }

    #[test]
    fn import_refuses_a_missing_file_without_running_winget() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new();

        let err = import(&runner, &dir.path().join("absent.json")).unwrap_err();
        assert!(matches!(err.root(), Error::MissingFile { .. }));

        let error = chain(&err);
        assert!(
            error.contains("no app list to import"),
            "unexpected: {error}"
        );
        assert!(
            runner.calls().is_empty(),
            "winget should not have been called"
        );
    }

    #[test]
    fn parses_packages_from_every_source() {
        let export = parse_export(SAMPLE_EXPORT).unwrap();

        assert_eq!(export.sources.len(), 2);
        assert_eq!(export.package_count(), 3);
        assert_eq!(
            export.package_ids(),
            vec!["Mozilla.Firefox", "Git.Git", "9WZDNCRFJ3PZ"]
        );
    }

    #[test]
    fn keeps_pinned_versions_and_tolerates_missing_ones() {
        let export = parse_export(SAMPLE_EXPORT).unwrap();
        let packages: Vec<&Package> = export.packages().collect();

        assert_eq!(packages[0].version, None);
        assert_eq!(packages[1].version.as_deref(), Some("2.47.0"));
    }

    #[test]
    fn parses_an_export_with_no_sources() {
        let export = parse_export(r#"{ "WinGetVersion": "1.9.25180" }"#).unwrap();

        assert_eq!(export.sources, [] as [Source; 0]);
        assert_eq!(export.package_count(), 0);
        assert_eq!(export.package_ids(), [] as [&str; 0]);
    }

    #[test]
    fn rejects_a_malformed_export() {
        assert!(parse_export("{ not json").is_err());
        assert!(parse_export(r#"{ "Sources": [ { "Packages": [ {} ] } ] }"#).is_err());
    }

    #[test]
    fn reads_an_export_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("winget.json");
        fs::write(&path, SAMPLE_EXPORT).unwrap();

        assert_eq!(read_export(&path).unwrap().package_count(), 3);
    }

    #[test]
    fn reading_a_missing_export_reports_the_path() {
        let dir = tempfile::tempdir().unwrap();

        let error = chain(&read_export(&dir.path().join("absent.json")).unwrap_err());

        assert!(error.contains("absent.json"), "unexpected error: {error}");
    }

    /// Exercises the real `winget` on the host, to catch the day Microsoft
    /// changes the export schema out from under [`Export`].
    ///
    /// Ignored by default (needs a Windows host with `winget` installed); run
    /// with `cargo test -p lemmigrate-core -- --ignored`.
    #[test]
    #[ignore = "requires a real winget installation"]
    fn smoke_test_against_the_real_winget() {
        let runner = crate::process::SystemRunner;
        assert!(
            is_available(&runner),
            "winget is not available on this host"
        );

        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("apps").join("winget.json");

        export(&runner, &out).unwrap();
        let export = read_export(&out).unwrap();

        assert!(
            export.package_count() > 0,
            "real export parsed to zero packages — the schema may have changed"
        );
    }

    #[test]
    fn export_survives_a_round_trip_through_our_own_model() {
        let export = parse_export(SAMPLE_EXPORT).unwrap();
        let json = serde_json::to_string(&export).unwrap();

        assert_eq!(parse_export(&json).unwrap(), export);
    }
}
