//! Orchestrates `lemmigrate capture` (SPEC.md §6).
//!
//! The order matters: apps and Wi-Fi are exported into a small staging
//! directory first, then the user's folders are hashed *in place*, then one
//! manifest covering everything is written, and finally the whole lot is
//! streamed into the `.lmg`.
//!
//! No optional step is allowed to sink the capture. A machine with no `winget`,
//! no wireless adapter, or a locked file still produces a restorable archive —
//! what was missed is reported instead.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::{Error, Result, ResultExt as _};
use crate::manifest::{self, MANIFEST_FILE_NAME, Manifest};
use crate::packager::{self, ArchiveEntry, PackSummary};
use crate::process::{CommandOutput, CommandRunner};
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
use crate::scanner::{self, SkippedFile};
use crate::{wallpaper, wifi, winget};

/// Optional migration categories, mirroring the category checklist of macOS
/// Migration Assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    /// Installed application list (`winget export` / `winget import`).
    pub apps: bool,
    /// Saved wireless network profiles (`netsh wlan`).
    pub wifi: bool,
    /// Desktop wallpaper image and registry setting.
    pub wallpaper: bool,
}

impl Selection {
    /// Selects every optional category (`apps`, `wifi`, and `wallpaper`).
    #[must_use]
    pub const fn all() -> Self {
        Self {
            apps: true,
            wifi: true,
            wallpaper: true,
        }
    }

    /// Selects no optional categories (user folders only).
    #[must_use]
    pub const fn none() -> Self {
        Self {
            apps: false,
            wifi: false,
            wallpaper: false,
        }
    }
}

impl Default for Selection {
    fn default() -> Self {
        Self::all()
    }
}

/// What to capture and where to put it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureOptions {
    /// Destination `.lmg` path.
    pub archive_path: PathBuf,
    /// Absolute paths of the user folders to include.
    pub directories: Vec<PathBuf>,
    /// Which optional system categories to include alongside `directories`.
    pub selection: Selection,
    /// Optional canonical archive folder aliases for relocated Windows Known
    /// Folders (e.g. `C:\Users\ASUS\OneDrive\Dokumen` -> `"Documents"`).
    #[serde(default)]
    pub folder_names: BTreeMap<PathBuf, String>,
}

/// How one optional capture or restore step turned out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum StepStatus {
    /// Completed, with a human-readable summary.
    Done(String),
    /// Attempted or unavailable, with the reason. Not an error.
    Skipped(String),
    /// Turned off by the caller.
    Disabled,
}

impl StepStatus {
    /// Returns `true` if the step succeeded.
    #[must_use]
    pub fn is_done(&self) -> bool {
        matches!(self, Self::Done(_))
    }

    /// The summary detail or skip reason, for human-readable output.
    #[must_use]
    pub fn detail(&self) -> &str {
        match self {
            Self::Done(detail) | Self::Skipped(detail) => detail,
            Self::Disabled => "disabled",
        }
    }
}

/// What a capture produced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureReport {
    /// Path where the `.lmg` archive was written.
    pub archive_path: PathBuf,
    /// Detected source Windows label (e.g. `"Windows 11 (build 26200)"`).
    pub source_os: String,
    /// Outcome of the `winget export` step.
    pub apps: StepStatus,
    /// Outcome of the Wi-Fi profile export step.
    pub wifi: StepStatus,
    /// Outcome of the desktop wallpaper capture step.
    pub wallpaper: StepStatus,
    /// Number of user files captured.
    pub files: usize,
    /// Size of those user files before compression, in bytes.
    pub file_bytes: u64,
    /// User files or symlinks that could not be read.
    pub skipped: Vec<SkippedFile>,
    /// Final compression and archive byte counts.
    pub pack: PackSummary,
}

/// Runs a capture end to end.
///
/// # Errors
///
/// Returns an error if the temporary staging directory cannot be created, if
/// any requested user directory in `options.directories` does not exist, or if
/// writing the final `.lmg` archive fails.
pub fn run(options: &CaptureOptions, runner: &dyn CommandRunner) -> Result<CaptureReport> {
    run_with_progress(options, runner, &NoopProgress, &CancelToken::new())
}

/// Runs a capture end to end while emitting real-time [`ProgressEvent`] updates
/// and supporting cooperative cancellation via `cancel`.
///
/// If cancelled at any stage (including mid-pack), no partial `.lmg` file is
/// left at `options.archive_path`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered, or an error if staging
/// creation, directory scanning, or archive writing fails.
pub fn run_with_progress(
    options: &CaptureOptions,
    runner: &dyn CommandRunner,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<CaptureReport> {
    cancel.check()?;
    let staging = tempfile::tempdir().context("failed to create a staging directory")?;
    let source_os = detect_source_os(runner);

    if options.selection.apps {
        sink.on_progress(&ProgressEvent::phase(ProgressPhase::ExportingApps));
    }
    cancel.check()?;
    let apps = capture_apps(options, runner, staging.path());

    if options.selection.wifi {
        sink.on_progress(&ProgressEvent::phase(ProgressPhase::ExportingWifi));
    }
    cancel.check()?;
    let wifi = capture_wifi(options, runner, staging.path());

    if options.selection.wallpaper {
        sink.on_progress(&ProgressEvent::phase(ProgressPhase::CapturingWallpaper));
    }
    cancel.check()?;
    let wallpaper = capture_wallpaper(options, runner, staging.path());

    let mut named_dirs = Vec::with_capacity(options.directories.len());
    for dir in &options.directories {
        let alias = options.folder_names.get(dir).cloned().or_else(|| {
            dir.file_name()
                .map(|leaf| leaf.to_string_lossy().into_owned())
        });
        let name = alias.ok_or_else(|| Error::UnsafeArchivePath {
            detail: format!("cannot derive a folder name for `{}`", dir.display()),
        })?;
        named_dirs.push((name, dir.clone()));
    }
    let scan = scanner::scan_named_with_progress(&named_dirs, sink, cancel)?;

    let mut manifest = Manifest::new(&source_os)
        .with_apps(apps.is_done())
        .with_wifi(wifi.is_done());

    // Generated artifacts are hashed too, so restore can verify the whole
    // archive and not just the user's files.
    let mut entries = stage_entries(staging.path(), &mut manifest, cancel)?;
    scan.record_in(&mut manifest)?;
    entries.extend(scan.archive_entries());

    let manifest_path = staging.path().join(MANIFEST_FILE_NAME);
    manifest.write_to(&manifest_path)?;
    entries.push(ArchiveEntry::new(MANIFEST_FILE_NAME, &manifest_path));

    let pack = packager::pack_entries_with_progress(entries, &options.archive_path, sink, cancel)?;
    sink.on_progress(&ProgressEvent::phase(ProgressPhase::Completed));

    Ok(CaptureReport {
        archive_path: options.archive_path.clone(),
        source_os,
        apps,
        wifi,
        wallpaper,
        files: scan.files.len(),
        file_bytes: scan.total_bytes(),
        skipped: scan.skipped,
        pack,
    })
}

/// Exports the installed app list, degrading to [`StepStatus::Skipped`] rather
/// than failing the capture.
fn capture_apps(
    options: &CaptureOptions,
    runner: &dyn CommandRunner,
    staging: &Path,
) -> StepStatus {
    if !options.selection.apps {
        return StepStatus::Disabled;
    }
    if !winget::is_available(runner) {
        return StepStatus::Skipped("winget is not available on this machine".to_string());
    }

    let out = manifest::resolve_under(staging, winget::ARCHIVE_PATH);
    match winget::export(runner, &out) {
        Err(error) => StepStatus::Skipped(error.display_chain()),
        Ok(()) => match winget::read_export(&out) {
            Ok(export) => StepStatus::Done(format!("{} packages", export.package_count())),
            // The file exists but we cannot read it back, so restore could not
            // either. Keep it in the archive, but do not claim it is usable.
            Err(error) => StepStatus::Skipped(error.display_chain()),
        },
    }
}

/// Exports Wi-Fi profiles, degrading to [`StepStatus::Skipped`] on a machine
/// with no wireless adapter.
///
/// What `netsh` printed is cross-checked against what actually landed on disk.
/// Trusting its stdout alone could mark `wifi_included: true` on an archive
/// holding no profiles at all.
fn capture_wifi(
    options: &CaptureOptions,
    runner: &dyn CommandRunner,
    staging: &Path,
) -> StepStatus {
    if !options.selection.wifi {
        return StepStatus::Disabled;
    }

    let folder = manifest::resolve_under(staging, wifi::ARCHIVE_DIR);

    let announced = match wifi::export_all(runner, &folder) {
        Ok(profiles) => profiles.len(),
        Err(error) => return StepStatus::Skipped(error.display_chain()),
    };

    let on_disk = match wifi::profiles_in(&folder) {
        Ok(profiles) => profiles.len(),
        Err(error) => return StepStatus::Skipped(error.display_chain()),
    };

    match on_disk {
        0 => StepStatus::Skipped("no saved Wi-Fi profiles".to_string()),
        found if found < announced => StepStatus::Done(format!(
            "{found} profiles ({} announced by netsh but not written)",
            announced - found
        )),
        found => StepStatus::Done(format!("{found} profiles")),
    }
}

/// Copies the desktop wallpaper into staging.
fn capture_wallpaper(
    options: &CaptureOptions,
    runner: &dyn CommandRunner,
    staging: &Path,
) -> StepStatus {
    if !options.selection.wallpaper {
        return StepStatus::Disabled;
    }

    match wallpaper::export(runner, staging) {
        Ok(Some(archive_path)) => StepStatus::Done(archive_path),
        Ok(None) => StepStatus::Skipped("no wallpaper is set".to_string()),
        Err(error) => StepStatus::Skipped(error.display_chain()),
    }
}

/// Hashes everything already in the staging directory and records it.
///
/// Runs before `manifest.json` is written, so the manifest never tries to
/// contain its own hash.
fn stage_entries(
    staging: &Path,
    manifest: &mut Manifest,
    cancel: &CancelToken,
) -> Result<Vec<ArchiveEntry>> {
    let mut entries = Vec::new();

    for entry in WalkDir::new(staging).min_depth(1).sort_by_file_name() {
        cancel.check()?;
        let entry = entry.with_context(|| format!("failed to walk `{}`", staging.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }

        let relative =
            entry
                .path()
                .strip_prefix(staging)
                .map_err(|_| Error::UnsafeArchivePath {
                    detail: "walked outside the staging directory".to_string(),
                })?;
        let archive_path = manifest::normalize_archive_path(relative)?;

        manifest.add_file(&archive_path, entry.path())?;
        entries.push(ArchiveEntry::new(archive_path, entry.path()));
    }

    Ok(entries)
}

/// Best-effort OS name for `manifest.source_os`, via `cmd /c ver`.
///
/// Falls back to a generic label; this is a label for humans reading a
/// manifest, never something restore branches on.
#[must_use]
pub fn detect_source_os(runner: &dyn CommandRunner) -> String {
    runner
        .run("cmd", &[OsString::from("/c"), OsString::from("ver")])
        .ok()
        .filter(CommandOutput::success)
        .and_then(|output| parse_os_name(&output.stdout))
        .unwrap_or_else(|| "Windows".to_string())
}

/// Turns `Microsoft Windows [Version 10.0.26200.7171]` into `Windows 11`.
///
/// Windows 11 kept the major version at 10.0; the build number is the only
/// thing that distinguishes it, with 22000 as the cutoff.
fn parse_os_name(ver_output: &str) -> Option<String> {
    let version = ver_output
        .split(['[', ']'])
        .find(|part| part.trim_start().starts_with("Version "))?
        .trim()
        .strip_prefix("Version ")?;

    let build: u32 = version.split('.').nth(2)?.trim().parse().ok()?;
    let name = if build >= 22_000 {
        "Windows 11"
    } else {
        "Windows 10"
    };

    Some(format!("{name} (build {build})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::packager;
    use crate::process::testing::FakeRunner;

    use std::ffi::OsString;
    use std::fs;

    use tempfile::TempDir;

    /// `netsh wlan export` output for two profiles.
    const WIFI_OUTPUT: &str = "Interface profile \"Home\" is saved in file \".\\Wi-Fi-Home.xml\"\r\n\
         Interface profile \"Kantor\" is saved in file \".\\Wi-Fi-Kantor.xml\"\r\n";

    const WINGET_EXPORT: &str = r#"{"Sources":[{"Packages":[
        {"PackageIdentifier":"Mozilla.Firefox"},{"PackageIdentifier":"Git.Git"}]}]}"#;

    fn profile_xml(name: &str) -> String {
        format!("<?xml version=\"1.0\"?>\n<WLANProfile><name>{name}</name></WLANProfile>")
    }

    fn documents() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Documents");
        fs::create_dir_all(root.join("Kuliah")).unwrap();
        fs::write(root.join("notes.txt"), b"abc").unwrap();
        fs::write(root.join("Kuliah").join("skripsi.docx"), b"bab satu").unwrap();
        dir
    }

    /// Wallpaper is off here so these tests stay about apps, Wi-Fi and files;
    /// it has its own tests below.
    fn options(archive: &Path, dirs: Vec<PathBuf>) -> CaptureOptions {
        CaptureOptions {
            archive_path: archive.to_path_buf(),
            directories: dirs,
            selection: Selection {
                wallpaper: false,
                ..Selection::all()
            },
            folder_names: BTreeMap::new(),
        }
    }

    /// Reads the directory out of a `folder=<dir>` argument.
    fn folder_arg(arg: &OsString) -> PathBuf {
        PathBuf::from(
            arg.to_string_lossy()
                .strip_prefix("folder=")
                .expect("expected a folder= argument")
                .to_string(),
        )
    }

    /// A runner scripted for the four commands a full capture issues, including
    /// the files `winget` and `netsh` would really have written.
    fn full_runner() -> FakeRunner {
        FakeRunner::new()
            .ok("\r\nMicrosoft Windows [Version 10.0.26200.7171]\r\n")
            .ok("v1.29.279.0")
            .ok_writing("", |args| {
                // winget export -o <path> --accept-source-agreements
                let out = PathBuf::from(&args[2]);
                fs::create_dir_all(out.parent().unwrap()).unwrap();
                fs::write(out, WINGET_EXPORT).unwrap();
            })
            .ok_writing(WIFI_OUTPUT, |args| {
                // netsh wlan export profile key=clear folder=<dir>
                let folder = folder_arg(&args[4]);
                fs::write(folder.join("Wi-Fi-Home.xml"), profile_xml("Home")).unwrap();
                fs::write(folder.join("Wi-Fi-Kantor.xml"), profile_xml("Kantor")).unwrap();
            })
    }

    #[test]
    fn captures_files_apps_and_wifi_into_one_archive() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let runner = full_runner();
        let report = run(
            &options(&archive, vec![dir.path().join("Documents")]),
            &runner,
        )
        .unwrap();

        assert_eq!(report.files, 2);
        assert_eq!(report.file_bytes, 3 + 8);
        assert_eq!(report.skipped, [] as [SkippedFile; 0]);
        assert_eq!(report.source_os, "Windows 11 (build 26200)");
        assert_eq!(report.apps, StepStatus::Done("2 packages".to_string()));
        assert_eq!(report.wifi, StepStatus::Done("2 profiles".to_string()));

        assert_eq!(
            runner.command_lines(),
            vec![
                "cmd /c ver".to_string(),
                "winget --version".to_string(),
                format!(
                    "winget export -o {} --accept-source-agreements",
                    runner.calls()[2].args[2]
                ),
                // args[4] is already the `folder=<dir>` argument.
                format!(
                    "netsh wlan export profile key=clear {}",
                    runner.calls()[3].args[4]
                ),
            ]
        );

        let manifest = packager::read_manifest(&archive).unwrap();
        assert_eq!(manifest.source_os, "Windows 11 (build 26200)");
        assert!(manifest.apps_included);
        assert!(manifest.wifi_included);

        // Generated artifacts are hashed alongside the user's files, so the
        // whole archive can be verified on restore.
        let mut paths: Vec<&str> = manifest
            .files
            .iter()
            .map(|file| file.relative_path.as_str())
            .collect();
        paths.sort_unstable();
        assert_eq!(
            paths,
            vec![
                "apps/winget.json",
                "files/Documents/Kuliah/skripsi.docx",
                "files/Documents/notes.txt",
                "settings/wifi/Wi-Fi-Home.xml",
                "settings/wifi/Wi-Fi-Kantor.xml",
            ]
        );
    }

    #[test]
    fn marks_wifi_skipped_when_netsh_announces_profiles_it_never_wrote() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        // netsh claims two profiles but writes nothing — the archive must not
        // claim to carry Wi-Fi settings it does not have.
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok("v1.29.279.0")
            .ok_writing("", |args| {
                let out = PathBuf::from(&args[2]);
                fs::create_dir_all(out.parent().unwrap()).unwrap();
                fs::write(out, WINGET_EXPORT).unwrap();
            })
            .ok(WIFI_OUTPUT);

        let report = run(
            &options(&archive, vec![dir.path().join("Documents")]),
            &runner,
        )
        .unwrap();

        assert_eq!(
            report.wifi,
            StepStatus::Skipped("no saved Wi-Fi profiles".to_string())
        );
        assert!(!packager::read_manifest(&archive).unwrap().wifi_included);
    }

    #[test]
    fn archive_round_trips_and_verifies_after_capture() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        run(
            &options(&archive, vec![dir.path().join("Documents")]),
            &full_runner(),
        )
        .unwrap();

        let restored = tempfile::tempdir().unwrap();
        packager::unpack(&archive, restored.path()).unwrap();

        let manifest = Manifest::read_from(&restored.path().join(MANIFEST_FILE_NAME)).unwrap();
        let issues = manifest.verify_files(restored.path()).unwrap();

        assert_eq!(issues, [] as [manifest::VerificationIssue; 0]);
        assert_eq!(
            fs::read_to_string(restored.path().join("files/Documents/notes.txt")).unwrap(),
            "abc"
        );
    }

    #[test]
    fn capture_survives_a_machine_without_winget() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        // `cmd /c ver` succeeds, `winget --version` does not.
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.19045.4651]")
            .fail(9009, "'winget' is not recognized")
            .ok(WIFI_OUTPUT);

        let report = run(
            &options(&archive, vec![dir.path().join("Documents")]),
            &runner,
        )
        .unwrap();

        assert!(matches!(report.apps, StepStatus::Skipped(_)));
        assert!(report.apps.detail().contains("not available"));
        assert_eq!(report.source_os, "Windows 10 (build 19045)");

        // Still a usable archive: the manifest records that apps are absent.
        let manifest = packager::read_manifest(&archive).unwrap();
        assert!(!manifest.apps_included);
        assert_eq!(report.files, 2);
    }

    #[test]
    fn capture_survives_a_machine_without_a_wireless_adapter() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok("v1.29.279.0")
            .ok_writing("", |args| {
                let out = PathBuf::from(&args[2]);
                fs::create_dir_all(out.parent().unwrap()).unwrap();
                fs::write(out, WINGET_EXPORT).unwrap();
            })
            .fail(1, "There is no wireless interface on the system.");

        let report = run(
            &options(&archive, vec![dir.path().join("Documents")]),
            &runner,
        )
        .unwrap();

        assert!(matches!(report.wifi, StepStatus::Skipped(_)));
        assert!(report.wifi.detail().contains("no wireless interface"));

        // Apps still made it, so only Wi-Fi is marked absent.
        let manifest = packager::read_manifest(&archive).unwrap();
        assert!(manifest.apps_included);
        assert!(!manifest.wifi_included);
    }

    #[test]
    fn disabled_steps_are_not_attempted() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let runner = FakeRunner::new().ok("Microsoft Windows [Version 10.0.26200.7171]");
        let mut options = options(&archive, vec![dir.path().join("Documents")]);
        options.selection = Selection::none();

        let report = run(&options, &runner).unwrap();

        assert_eq!(report.apps, StepStatus::Disabled);
        assert_eq!(report.wifi, StepStatus::Disabled);
        // Only `cmd /c ver` ran.
        assert_eq!(runner.command_lines(), vec!["cmd /c ver"]);
    }

    #[test]
    fn a_mistyped_directory_fails_the_capture() {
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let error = run(
            &options(&archive, vec![out.path().join("Dokuments")]),
            &full_runner(),
        )
        .unwrap_err()
        .to_string();

        assert!(error.contains("is not a directory"), "unexpected: {error}");
        assert!(!archive.exists(), "no archive should have been written");
    }

    #[test]
    fn captures_the_desktop_wallpaper() {
        let dir = documents();
        let paper = dir.path().join("current.png");
        // PNG magic bytes, so the archive entry keeps the .png extension.
        fs::write(&paper, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).unwrap();

        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let mut options = options(&archive, vec![dir.path().join("Documents")]);
        options.selection = Selection {
            wallpaper: true,
            ..Selection::none()
        };

        // `cmd /c ver`, then `reg query` for the wallpaper path.
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok(&format!(
                "    WallPaper    REG_SZ    {}\r\n",
                paper.display()
            ));

        let report = run(&options, &runner).unwrap();

        assert_eq!(
            report.wallpaper,
            StepStatus::Done("settings/wallpaper.png".to_string())
        );

        // It is in the archive and covered by a hash like everything else.
        let manifest = packager::read_manifest(&archive).unwrap();
        assert!(manifest.entry("settings/wallpaper.png").is_some());
    }

    #[test]
    fn capture_survives_a_desktop_with_no_wallpaper() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let mut options = options(&archive, vec![dir.path().join("Documents")]);
        options.selection = Selection {
            wallpaper: true,
            ..Selection::none()
        };

        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok("    WallPaper    REG_SZ    \r\n");

        let report = run(&options, &runner).unwrap();

        assert_eq!(
            report.wallpaper,
            StepStatus::Skipped("no wallpaper is set".to_string())
        );
        assert_eq!(report.files, 2, "files are still captured");
    }

    #[test]
    fn a_wallpaper_failure_does_not_sink_the_capture() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let mut options = options(&archive, vec![dir.path().join("Documents")]);
        options.selection = Selection {
            wallpaper: true,
            ..Selection::none()
        };

        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .fail(1, "ERROR: Access is denied.");

        let report = run(&options, &runner).unwrap();

        assert!(matches!(report.wallpaper, StepStatus::Skipped(_)));
        assert!(archive.is_file(), "the archive must still be written");
    }

    #[test]
    fn step_status_reports_its_detail() {
        assert!(StepStatus::Done("3 packages".into()).is_done());
        assert!(!StepStatus::Skipped("nope".into()).is_done());
        assert!(!StepStatus::Disabled.is_done());
        assert_eq!(StepStatus::Disabled.detail(), "disabled");
        assert_eq!(StepStatus::Done("3 packages".into()).detail(), "3 packages");
    }

    #[test]
    fn parses_the_windows_version_banner() {
        assert_eq!(
            parse_os_name("\r\nMicrosoft Windows [Version 10.0.26200.7171]\r\n").as_deref(),
            Some("Windows 11 (build 26200)")
        );
        assert_eq!(
            parse_os_name("Microsoft Windows [Version 10.0.19045.4651]").as_deref(),
            Some("Windows 10 (build 19045)")
        );
        // 22000 is the first Windows 11 build.
        assert_eq!(
            parse_os_name("Microsoft Windows [Version 10.0.22000.1]").as_deref(),
            Some("Windows 11 (build 22000)")
        );
        assert_eq!(
            parse_os_name("Microsoft Windows [Version 10.0.21996.1]").as_deref(),
            Some("Windows 10 (build 21996)")
        );
    }

    #[test]
    fn falls_back_when_the_version_banner_is_unreadable() {
        assert_eq!(parse_os_name(""), None);
        assert_eq!(parse_os_name("Microsoft Windows"), None);
        assert_eq!(parse_os_name("[Version abc]"), None);
        assert_eq!(parse_os_name("[Version 10.0]"), None);

        // And the public entry point degrades rather than failing.
        assert_eq!(
            detect_source_os(&FakeRunner::new().fail(1, "no cmd")),
            "Windows"
        );
    }

    #[test]
    fn winget_export_is_written_to_the_documented_archive_path() {
        // Guards SPEC.md §4: the staging path must mirror the archive layout.
        assert_eq!(winget::ARCHIVE_PATH, "apps/winget.json");
        assert_eq!(wifi::ARCHIVE_DIR, "settings/wifi");
    }

    #[test]
    fn run_with_progress_streams_ordered_phases_and_completes() {
        let dir = documents();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        let phases = std::sync::Mutex::new(Vec::new());

        let report = run_with_progress(
            &options(&archive, vec![dir.path().join("Documents")]),
            &full_runner(),
            &|event: &ProgressEvent| {
                let mut guard = phases.lock().unwrap();
                if guard.last() != Some(&event.phase) {
                    guard.push(event.phase);
                }
            },
            &CancelToken::new(),
        )
        .unwrap();

        assert_eq!(report.files, 2);
        assert_eq!(
            *phases.lock().unwrap(),
            vec![
                ProgressPhase::ExportingApps,
                ProgressPhase::ExportingWifi,
                ProgressPhase::ScanningFiles,
                ProgressPhase::PackingArchive,
                ProgressPhase::Completed,
            ]
        );
    }
}
