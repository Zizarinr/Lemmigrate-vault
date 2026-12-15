//! Orchestrates `lemmigrate restore` (SPEC.md §6).
//!
//! Restore is split in two on purpose:
//!
//! 1. [`prepare`] extracts the archive to a temp directory and re-hashes every
//!    file against the manifest. Nothing on the target machine is touched.
//! 2. [`PreparedRestore::apply`] carries out the plan.
//!
//! `--dry-run` is simply step 1 without step 2, which means the plan a user
//! reviews is the exact plan that would run — not a separate code path that can
//! drift from it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use crate::capture::{Selection, StepStatus};
use crate::error::{Error, Result, ResultExt as _};
use crate::known_folders::{self, RESCUE_DIR_NAME};
use crate::manifest::{self, Manifest, VerificationIssue};
use crate::packager;
use crate::process::CommandRunner;
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
use crate::scanner::{FILES_PREFIX, SkippedFile};
use crate::{wallpaper, wifi, winget};

/// Policy controlling whether existing destination files may be overwritten.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverwritePolicy {
    /// Keep any file that already exists at the destination (safe default).
    #[default]
    SkipExisting,
    /// Replace existing destination files with their archived versions.
    Overwrite,
}

impl OverwritePolicy {
    /// Returns `true` when existing files should be overwritten.
    #[must_use]
    pub const fn is_overwrite(self) -> bool {
        matches!(self, Self::Overwrite)
    }
}

/// What to restore and where.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOptions {
    /// Path of the `.lmg` archive to restore.
    pub archive_path: PathBuf,
    /// Root the archive's `files/` tree is written under, normally the user's
    /// profile directory.
    pub destination: PathBuf,
    /// How to handle files that already exist under `destination`.
    pub overwrite: OverwritePolicy,
    /// Which optional categories (`apps`, `wifi`, `wallpaper`) to apply.
    pub selection: Selection,
    /// Optional per-folder Known Folder destinations resolved from Windows
    /// `User Shell Folders` (e.g. `"Documents"` -> `C:\Users\ASUS\OneDrive\Dokumen`).
    #[serde(default)]
    pub folder_targets: BTreeMap<String, PathBuf>,
}

/// Records a top-level folder that was automatically redirected to a safe
/// rescue directory because its configured target path was broken or missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderRedirect {
    /// Canonical archive folder name (e.g. `"Videos"`).
    pub folder: String,
    /// Unusable destination path that was avoided.
    pub original_target: PathBuf,
    /// Safe rescue folder used instead (under `Lemmigrate-Restored`).
    pub fallback_target: PathBuf,
    /// Human-readable reason why `original_target` could not be used.
    pub reason: String,
}

/// What would happen to one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileAction {
    /// Not present on the target; will be written.
    Create,
    /// Present and will be replaced, because [`OverwritePolicy::Overwrite`] was requested.
    Overwrite,
    /// Present and will be left alone.
    SkipExisting,
}

/// One file in the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedFile {
    /// Path inside the archive (e.g. `files/Documents/notes.txt`).
    pub archive_path: String,
    /// Target path on the destination filesystem.
    pub destination: PathBuf,
    /// Planned write or skip decision.
    pub action: FileAction,
}

/// Everything a restore would do, before anything is done.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestorePlan {
    /// Parsed `manifest.json` from the archive.
    pub manifest: Manifest,
    /// Planned actions for every user file under `files/`.
    pub files: Vec<PlannedFile>,
    /// Package identifiers `winget import` would install.
    pub packages: Vec<String>,
    /// Names of the Wi-Fi profiles that would be imported.
    pub wifi_profiles: Vec<String>,
    /// Where the archive's wallpaper would be installed, if it has one.
    pub wallpaper: Option<PathBuf>,
    /// Files whose checksum did not match, or that are missing. A non-empty
    /// list blocks [`PreparedRestore::apply`].
    pub issues: Vec<VerificationIssue>,
    /// Folders automatically redirected to `Lemmigrate-Restored/<Folder>` due to
    /// broken NTFS junctions or missing secondary drives on the target PC.
    #[serde(default)]
    pub redirected_folders: Vec<FolderRedirect>,
}

impl RestorePlan {
    /// Whether every file in the archive matched its recorded hash.
    #[must_use]
    pub fn is_verified(&self) -> bool {
        self.issues.is_empty()
    }

    /// Count of files that will be created or overwritten.
    #[must_use]
    pub fn files_to_write(&self) -> usize {
        self.files
            .iter()
            .filter(|file| file.action != FileAction::SkipExisting)
            .count()
    }

    /// Count of existing files that will be skipped.
    #[must_use]
    pub fn files_to_skip(&self) -> usize {
        self.files.len() - self.files_to_write()
    }
}

/// What a restore actually did.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    /// Number of user files written to the destination.
    pub files_written: usize,
    /// Number of existing user files left untouched.
    pub files_skipped: usize,
    /// Total bytes written to the destination.
    pub bytes_written: u64,
    /// Outcome of `winget import`.
    pub apps: StepStatus,
    /// Outcome of Wi-Fi profile imports.
    pub wifi: StepStatus,
    /// Outcome of wallpaper installation.
    pub wallpaper: StepStatus,
    /// Wi-Fi profiles that failed to import, with the reason. One bad profile
    /// does not stop the others.
    pub wifi_failures: Vec<String>,
    /// Folders redirected to `Lemmigrate-Restored/<Folder>` during planning or execution.
    #[serde(default)]
    pub redirected_folders: Vec<FolderRedirect>,
    /// Individual user files that could not be written even after fallback rescue,
    /// recorded non-fatally so the rest of the migration completes.
    #[serde(default)]
    pub file_failures: Vec<SkippedFile>,
}

/// An extracted, verified archive and the plan derived from it.
///
/// Holds the temp directory open: dropping this cleans up the extraction.
#[derive(Debug)]
pub struct PreparedRestore {
    staging: TempDir,
    plan: RestorePlan,
}

impl PreparedRestore {
    /// Inspects the verified restore plan prior to applying changes.
    #[must_use]
    pub fn plan(&self) -> &RestorePlan {
        &self.plan
    }

    /// Temporary directory where the archive was extracted.
    #[must_use]
    pub fn staging_dir(&self) -> &Path {
        self.staging.path()
    }

    /// Carries out the plan: files, then Wi-Fi, wallpaper, and apps.
    ///
    /// Files come first because they are the irreplaceable part; app installs
    /// are the slowest and the most likely to need the network.
    ///
    /// # Errors
    ///
    /// Returns [`Error::VerificationFailed`] if any file in the archive failed
    /// SHA-256 verification, or an I/O error if copying user files to the
    /// destination fails.
    pub fn apply(
        &self,
        options: &RestoreOptions,
        runner: &dyn CommandRunner,
    ) -> Result<RestoreReport> {
        self.apply_with_progress(options, runner, &NoopProgress, &CancelToken::new())
    }

    /// Carries out the plan while emitting [`ProgressEvent`] updates and
    /// respecting cooperative cancellation via `cancel`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Cancelled`] if `cancel` is triggered,
    /// [`Error::VerificationFailed`] if any file failed SHA-256 verification,
    /// or an I/O error if copying user files to the destination fails.
    pub fn apply_with_progress(
        &self,
        options: &RestoreOptions,
        runner: &dyn CommandRunner,
        sink: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<RestoreReport> {
        cancel.check()?;
        if !self.plan.is_verified() {
            return Err(Error::VerificationFailed {
                issue_count: self.plan.issues.len(),
            });
        }

        let mut redirects = self.plan.redirected_folders.clone();
        let (files_written, bytes_written, file_failures) =
            self.restore_files(&options.destination, &mut redirects, sink, cancel)?;
        cancel.check()?;

        let (wifi, wifi_failures) = self.restore_wifi(options, runner, sink, cancel)?;
        cancel.check()?;

        let wallpaper = self.restore_wallpaper(options, runner, sink);
        cancel.check()?;

        let apps = self.restore_apps(options, runner, sink);
        sink.on_progress(&ProgressEvent::phase(ProgressPhase::Completed));

        Ok(RestoreReport {
            files_written,
            files_skipped: self.plan.files_to_skip(),
            bytes_written,
            apps,
            wifi,
            wallpaper,
            wifi_failures,
            redirected_folders: redirects,
            file_failures,
        })
    }

    /// Installs the archive's wallpaper and makes it current.
    fn restore_wallpaper(
        &self,
        options: &RestoreOptions,
        runner: &dyn CommandRunner,
        sink: &dyn ProgressSink,
    ) -> StepStatus {
        if !options.selection.wallpaper {
            return StepStatus::Disabled;
        }

        let (Some(source), Some(destination)) = (
            wallpaper::find_in(self.staging.path()),
            &self.plan.wallpaper,
        ) else {
            return StepStatus::Skipped("the archive has no wallpaper".to_string());
        };

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::RestoringWallpaper)
                .with_item(destination.display().to_string()),
        );

        match wallpaper::import(runner, &source, destination) {
            Ok(()) => StepStatus::Done(destination.display().to_string()),
            Err(error) => StepStatus::Skipped(error.display_chain()),
        }
    }

    fn restore_files(
        &self,
        destination_root: &Path,
        redirects: &mut Vec<FolderRedirect>,
        sink: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(usize, u64, Vec<SkippedFile>)> {
        let total_to_write = self.plan.files_to_write();
        let total_bytes: u64 = self
            .plan
            .files
            .iter()
            .filter(|file| file.action != FileAction::SkipExisting)
            .map(|file| {
                fs::metadata(manifest::resolve_under(
                    self.staging.path(),
                    &file.archive_path,
                ))
                .map_or(0, |meta| meta.len())
            })
            .sum();

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::RestoringFiles)
                .with_totals(total_to_write, total_bytes),
        );

        let mut written = 0usize;
        let mut bytes = 0u64;
        let mut failures = Vec::new();
        let prefix = format!("{FILES_PREFIX}/");

        for file in &self.plan.files {
            cancel.check()?;
            if file.action == FileAction::SkipExisting {
                continue;
            }

            let source = manifest::resolve_under(self.staging.path(), &file.archive_path);
            match copy_to_target(&source, &file.destination) {
                Ok(copied) => {
                    bytes += copied;
                    written += 1;
                }
                Err(primary_err) => {
                    // Emergency mid-flight rescue: if the target folder fails at
                    // write time (e.g. broken junction, Controlled Folder Access
                    // on a protected library, or detached secondary drive), try
                    // rescuing the file under `<destination>\Lemmigrate-Restored\<rel>`.
                    let rel = file
                        .archive_path
                        .strip_prefix(&prefix)
                        .unwrap_or(&file.archive_path);
                    let rescue_dest =
                        manifest::resolve_under(&destination_root.join(RESCUE_DIR_NAME), rel);

                    if rescue_dest != file.destination
                        && let Ok(copied) = copy_to_target(&source, &rescue_dest)
                    {
                        bytes += copied;
                        written += 1;
                        record_emergency_redirect(
                            redirects,
                            rel,
                            &file.destination,
                            destination_root,
                            &primary_err.to_string(),
                        );
                    } else {
                        failures.push(SkippedFile {
                            source: file.destination.clone(),
                            reason: primary_err.to_string(),
                        });
                    }
                }
            }

            sink.on_progress(
                &ProgressEvent::phase(ProgressPhase::RestoringFiles)
                    .with_totals(total_to_write, total_bytes)
                    .with_done(written + failures.len(), bytes)
                    .with_item(file.destination.display().to_string()),
            );
        }

        Ok((written, bytes, failures))
    }

    /// Imports each Wi-Fi profile, collecting failures instead of aborting.
    fn restore_wifi(
        &self,
        options: &RestoreOptions,
        runner: &dyn CommandRunner,
        sink: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<(StepStatus, Vec<String>)> {
        if !options.selection.wifi {
            return Ok((StepStatus::Disabled, Vec::new()));
        }
        if self.plan.wifi_profiles.is_empty() {
            return Ok((
                StepStatus::Skipped("the archive has no Wi-Fi profiles".to_string()),
                Vec::new(),
            ));
        }
        if !wifi::is_available(runner) {
            return Ok((
                StepStatus::Skipped("no wireless adapter on this machine".to_string()),
                Vec::new(),
            ));
        }

        let folder = manifest::resolve_under(self.staging.path(), wifi::ARCHIVE_DIR);
        let profiles = match wifi::profiles_in(&folder) {
            Ok(profiles) => profiles,
            Err(error) => return Ok((StepStatus::Skipped(error.display_chain()), Vec::new())),
        };

        let total = profiles.len();
        sink.on_progress(&ProgressEvent::phase(ProgressPhase::RestoringWifi).with_totals(total, 0));

        let mut imported = 0;
        let mut failures = Vec::new();

        for (index, profile) in profiles.iter().enumerate() {
            cancel.check()?;
            match wifi::import_profile(runner, &profile.path) {
                Ok(()) => imported += 1,
                Err(error) => {
                    failures.push(format!("{}: {}", profile.name, error.display_chain()));
                }
            }
            sink.on_progress(
                &ProgressEvent::phase(ProgressPhase::RestoringWifi)
                    .with_totals(total, 0)
                    .with_done(index + 1, 0)
                    .with_item(&profile.name),
            );
        }

        let status = if imported == 0 {
            StepStatus::Skipped(format!("all {} profiles failed to import", profiles.len()))
        } else {
            StepStatus::Done(format!("{imported} of {} profiles", profiles.len()))
        };

        Ok((status, failures))
    }

    fn restore_apps(
        &self,
        options: &RestoreOptions,
        runner: &dyn CommandRunner,
        sink: &dyn ProgressSink,
    ) -> StepStatus {
        if !options.selection.apps {
            return StepStatus::Disabled;
        }
        if self.plan.packages.is_empty() {
            return StepStatus::Skipped("the archive has no app list".to_string());
        }
        if !winget::is_available(runner) {
            return StepStatus::Skipped("winget is not available on this machine".to_string());
        }

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::RestoringApps)
                .with_totals(self.plan.packages.len(), 0),
        );

        let app_list = manifest::resolve_under(self.staging.path(), winget::ARCHIVE_PATH);
        match winget::import(runner, &app_list) {
            Ok(()) => StepStatus::Done(format!("{} packages requested", self.plan.packages.len())),
            Err(error) => StepStatus::Skipped(error.display_chain()),
        }
    }
}

/// Extracts and verifies an archive, then works out what restoring it would do.
///
/// Touches nothing outside its own temp directory, so this is safe to call for
/// `--dry-run`.
///
/// # Errors
///
/// Returns an error if creating the extraction temp directory fails, if the
/// archive cannot be unpacked or contains an unsafe path, or if `manifest.json`
/// is missing, malformed, or uses an unsupported schema version.
pub fn prepare(options: &RestoreOptions) -> Result<PreparedRestore> {
    prepare_with_progress(options, &NoopProgress, &CancelToken::new())
}

/// Extracts and verifies an archive while streaming
/// [`ProgressPhase::ExtractingArchive`] and [`ProgressPhase::VerifyingChecksums`]
/// events, supporting cooperative cancellation via `cancel`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered, or an error if
/// extraction or manifest parsing fails.
pub fn prepare_with_progress(
    options: &RestoreOptions,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PreparedRestore> {
    cancel.check()?;
    let staging = tempfile::tempdir().context("failed to create an extraction directory")?;

    packager::unpack_with_progress(&options.archive_path, staging.path(), sink, cancel)?;

    let manifest = Manifest::read_from(&staging.path().join(manifest::MANIFEST_FILE_NAME))?;
    let issues = manifest.verify_files_with_progress(staging.path(), sink, cancel)?;

    let (files, redirected_folders) = plan_files(&manifest, staging.path(), options)?;
    let packages = plan_packages(&manifest, staging.path());
    let wifi_profiles = plan_wifi(&manifest, staging.path());
    let wallpaper = plan_wallpaper(staging.path(), options);

    Ok(PreparedRestore {
        staging,
        plan: RestorePlan {
            manifest,
            files,
            packages,
            wifi_profiles,
            wallpaper,
            issues,
            redirected_folders,
        },
    })
}

/// Where the archive's wallpaper would be installed.
///
/// Somewhere permanent under the destination, because Windows re-reads the file
/// from this path on every sign-in.
fn plan_wallpaper(staging: &Path, options: &RestoreOptions) -> Option<PathBuf> {
    let source = wallpaper::find_in(staging)?;
    let file_name = source.file_name()?.to_str()?;

    let pictures_root = options
        .folder_targets
        .get("Pictures")
        .cloned()
        .unwrap_or_else(|| options.destination.join("Pictures"));

    let base_pictures = if known_folders::check_target_directory_health(&pictures_root).is_ok() {
        pictures_root
    } else {
        options.destination.join(RESCUE_DIR_NAME).join("Pictures")
    };

    Some(base_pictures.join("Lemmigrate").join(file_name))
}

/// Maps the archive's `files/` tree onto the destination, honouring healthy
/// Windows `User Shell Folders` mappings and automatically redirecting folders
/// whose target root is a broken junction or missing secondary drive.
fn plan_files(
    manifest: &Manifest,
    staging: &Path,
    options: &RestoreOptions,
) -> Result<(Vec<PlannedFile>, Vec<FolderRedirect>)> {
    let prefix = format!("{FILES_PREFIX}/");
    let mut planned = Vec::new();
    let mut resolved_roots: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut redirects: Vec<FolderRedirect> = Vec::new();

    for entry in &manifest.files {
        let Some(relative) = entry.relative_path.strip_prefix(&prefix) else {
            // `apps/` and `settings/` are handled by their own steps.
            continue;
        };

        // The archive path was validated on extraction; re-anchor it here so a
        // manifest entry cannot redirect the write either.
        let relative = crate::manifest::normalize_archive_path(Path::new(relative))?;
        let destination =
            resolve_planned_destination(&relative, options, &mut resolved_roots, &mut redirects);

        let action = if !destination.exists() {
            FileAction::Create
        } else if options.overwrite.is_overwrite() {
            FileAction::Overwrite
        } else {
            FileAction::SkipExisting
        };

        // Only plan files the archive actually delivered.
        if manifest::resolve_under(staging, &entry.relative_path).is_file() {
            planned.push(PlannedFile {
                archive_path: entry.relative_path.clone(),
                destination,
                action,
            });
        }
    }

    Ok((planned, redirects))
}

fn resolve_planned_destination(
    relative: &str,
    options: &RestoreOptions,
    resolved_roots: &mut BTreeMap<String, PathBuf>,
    redirects: &mut Vec<FolderRedirect>,
) -> PathBuf {
    let Some((top_folder, rest)) = relative.split_once('/') else {
        return manifest::resolve_under(&options.destination, relative);
    };

    let root = resolved_roots
        .entry(top_folder.to_string())
        .or_insert_with(|| choose_healthy_folder_root(top_folder, options, redirects));

    manifest::resolve_under(root, rest)
}

fn choose_healthy_folder_root(
    top_folder: &str,
    options: &RestoreOptions,
    redirects: &mut Vec<FolderRedirect>,
) -> PathBuf {
    let default_root = manifest::resolve_under(&options.destination, top_folder);
    let preferred = options
        .folder_targets
        .get(top_folder)
        .cloned()
        .unwrap_or_else(|| default_root.clone());

    match known_folders::check_target_directory_health(&preferred) {
        Ok(()) => preferred,
        Err(reason) => {
            // If a redirected Shell Folder (e.g. `D:\Videos`) is offline, try
            // `<destination>\Videos` next before falling back to `Lemmigrate-Restored`.
            if preferred != default_root
                && known_folders::check_target_directory_health(&default_root).is_ok()
            {
                redirects.push(FolderRedirect {
                    folder: top_folder.to_string(),
                    original_target: preferred,
                    fallback_target: default_root.clone(),
                    reason,
                });
                return default_root;
            }

            let rescue = options.destination.join(RESCUE_DIR_NAME).join(top_folder);
            redirects.push(FolderRedirect {
                folder: top_folder.to_string(),
                original_target: preferred,
                fallback_target: rescue.clone(),
                reason,
            });
            rescue
        }
    }
}

fn copy_to_target(source: &Path, destination: &Path) -> std::io::Result<u64> {
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, destination)
}

fn record_emergency_redirect(
    redirects: &mut Vec<FolderRedirect>,
    rel: &str,
    failed_dest: &Path,
    destination_root: &Path,
    reason: &str,
) {
    let top_folder = rel.split('/').next().unwrap_or(rel);
    if redirects.iter().any(|r| r.folder == top_folder) {
        return;
    }
    let orig = failed_dest
        .parent()
        .map_or_else(|| failed_dest.to_path_buf(), Path::to_path_buf);
    let fallback = destination_root.join(RESCUE_DIR_NAME).join(top_folder);
    redirects.push(FolderRedirect {
        folder: top_folder.to_string(),
        original_target: orig,
        fallback_target: fallback,
        reason: reason.to_string(),
    });
}

fn plan_packages(manifest: &Manifest, staging: &Path) -> Vec<String> {
    if !manifest.apps_included {
        return Vec::new();
    }

    winget::read_export(&manifest::resolve_under(staging, winget::ARCHIVE_PATH))
        .map(|export| {
            export
                .package_ids()
                .into_iter()
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn plan_wifi(manifest: &Manifest, staging: &Path) -> Vec<String> {
    if !manifest.wifi_included {
        return Vec::new();
    }

    wifi::profiles_in(&manifest::resolve_under(staging, wifi::ARCHIVE_DIR))
        .map(|profiles| profiles.into_iter().map(|profile| profile.name).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::ffi::OsString;

    use crate::capture::{self, CaptureOptions};
    use crate::process::testing::FakeRunner;

    use tempfile::TempDir;

    const WINGET_EXPORT: &str = r#"{"Sources":[{"Packages":[
        {"PackageIdentifier":"Mozilla.Firefox"},{"PackageIdentifier":"Git.Git"}]}]}"#;

    const WIFI_OUTPUT: &str =
        "Interface profile \"Home\" is saved in file \".\\Wi-Fi-Home.xml\"\r\n";

    const WLAN_INTERFACE_OUT: &str =
        "    GUID                   : 4961bc89-298f-4834-85bd-c5f9f4fbdf9c\r\n";

    fn profile_xml(name: &str) -> String {
        format!("<?xml version=\"1.0\"?>\n<WLANProfile><name>{name}</name></WLANProfile>")
    }

    fn folder_arg(arg: &OsString) -> PathBuf {
        PathBuf::from(
            arg.to_string_lossy()
                .strip_prefix("folder=")
                .expect("expected a folder= argument")
                .to_string(),
        )
    }

    /// Captures a real archive, so restore is always tested against something
    /// capture actually produced rather than a hand-built fixture.
    fn captured_archive() -> (TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let documents = home.path().join("Documents");
        fs::create_dir_all(documents.join("Kuliah")).unwrap();
        fs::write(documents.join("notes.txt"), b"abc").unwrap();
        fs::write(documents.join("Kuliah").join("skripsi.docx"), b"bab satu").unwrap();

        let archive = home.path().join("backup.lmg");
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok("v1.29.279.0")
            .ok_writing("", |args| {
                let out = PathBuf::from(&args[2]);
                fs::create_dir_all(out.parent().unwrap()).unwrap();
                fs::write(out, WINGET_EXPORT).unwrap();
            })
            .ok_writing(WIFI_OUTPUT, |args| {
                let folder = folder_arg(&args[4]);
                fs::write(folder.join("Wi-Fi-Home.xml"), profile_xml("Home")).unwrap();
            });

        capture::run(
            &CaptureOptions {
                archive_path: archive.clone(),
                directories: vec![documents],
                selection: Selection {
                    wallpaper: false,
                    ..Selection::all()
                },
                folder_names: BTreeMap::new(),
            },
            &runner,
        )
        .unwrap();

        (home, archive)
    }

    fn options(archive: &Path, destination: &Path) -> RestoreOptions {
        RestoreOptions {
            archive_path: archive.to_path_buf(),
            destination: destination.to_path_buf(),
            overwrite: OverwritePolicy::SkipExisting,
            selection: Selection {
                wallpaper: false,
                ..Selection::all()
            },
            folder_targets: BTreeMap::new(),
        }
    }

    #[test]
    fn plans_everything_an_archive_would_restore() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();

        let prepared = prepare(&options(&archive, target.path())).unwrap();
        let plan = prepared.plan();

        assert!(plan.is_verified(), "issues: {:?}", plan.issues);
        assert_eq!(plan.files.len(), 2);
        assert_eq!(plan.files_to_write(), 2);
        assert_eq!(plan.files_to_skip(), 0);
        assert_eq!(plan.packages, vec!["Mozilla.Firefox", "Git.Git"]);
        assert_eq!(plan.wifi_profiles, vec!["Home"]);
        assert_eq!(plan.manifest.source_os, "Windows 11 (build 26200)");
    }

    #[test]
    fn planning_maps_archive_paths_onto_the_destination() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();

        let prepared = prepare(&options(&archive, target.path())).unwrap();

        let notes = prepared
            .plan()
            .files
            .iter()
            .find(|file| file.archive_path == "files/Documents/notes.txt")
            .expect("notes.txt not planned");

        assert_eq!(
            notes.destination,
            target.path().join("Documents").join("notes.txt")
        );
        assert_eq!(notes.action, FileAction::Create);
    }

    #[test]
    fn a_dry_run_touches_nothing() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();

        let prepared = prepare(&options(&archive, target.path())).unwrap();

        assert!(prepared.plan().files_to_write() > 0);
        assert_eq!(
            fs::read_dir(target.path()).unwrap().count(),
            0,
            "preparing a restore must not write to the destination"
        );
    }

    #[test]
    fn restores_files_apps_and_wifi() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();
        // netsh show interfaces, netsh add profile (user=all), winget --version, winget import.
        let runner = FakeRunner::new()
            .ok(WLAN_INTERFACE_OUT)
            .ok("")
            .ok("v1.29.279.0")
            .ok("");
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(report.files_written, 2);
        assert_eq!(report.files_skipped, 0);
        assert_eq!(report.bytes_written, 3 + 8);
        assert_eq!(report.wifi_failures, [] as [String; 0]);
        assert_eq!(report.wifi, StepStatus::Done("1 of 1 profiles".to_string()));
        assert_eq!(
            report.apps,
            StepStatus::Done("2 packages requested".to_string())
        );

        assert_eq!(
            fs::read_to_string(target.path().join("Documents/notes.txt")).unwrap(),
            "abc"
        );
        assert_eq!(
            fs::read_to_string(target.path().join("Documents/Kuliah/skripsi.docx")).unwrap(),
            "bab satu"
        );
    }

    #[test]
    fn existing_files_are_left_alone_by_default() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        fs::create_dir_all(target.path().join("Documents")).unwrap();
        fs::write(
            target.path().join("Documents/notes.txt"),
            b"pekerjaan di laptop baru",
        )
        .unwrap();

        let options = options(&archive, target.path());
        let prepared = prepare(&options).unwrap();

        assert_eq!(prepared.plan().files_to_write(), 1);
        assert_eq!(prepared.plan().files_to_skip(), 1);

        let report = prepared.apply(&options, &FakeRunner::new()).unwrap();

        assert_eq!(report.files_written, 1);
        assert_eq!(report.files_skipped, 1);
        assert_eq!(
            fs::read_to_string(target.path().join("Documents/notes.txt")).unwrap(),
            "pekerjaan di laptop baru",
            "an existing file must not be clobbered"
        );
    }

    #[test]
    fn overwrite_replaces_existing_files() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        fs::create_dir_all(target.path().join("Documents")).unwrap();
        fs::write(target.path().join("Documents/notes.txt"), b"lama").unwrap();

        let mut options = options(&archive, target.path());
        options.overwrite = OverwritePolicy::Overwrite;

        let prepared = prepare(&options).unwrap();
        assert_eq!(prepared.plan().files_to_write(), 2);
        assert_eq!(
            prepared
                .plan()
                .files
                .iter()
                .filter(|file| file.action == FileAction::Overwrite)
                .count(),
            1
        );

        prepared.apply(&options, &FakeRunner::new()).unwrap();

        assert_eq!(
            fs::read_to_string(target.path().join("Documents/notes.txt")).unwrap(),
            "abc"
        );
    }

    #[test]
    fn a_tampered_archive_is_reported_and_blocks_apply() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();

        // Corrupt the extracted copy, as a bad USB stick would.
        fs::write(
            prepared.staging_dir().join("files/Documents/notes.txt"),
            b"rusak",
        )
        .unwrap();

        // Re-plan against the damaged extraction.
        let manifest = prepared.plan().manifest.clone();
        let issues = manifest.verify_files(prepared.staging_dir()).unwrap();
        assert_eq!(issues.len(), 1);

        let damaged = PreparedRestore {
            staging: prepared.staging,
            plan: RestorePlan {
                issues,
                ..prepared.plan
            },
        };

        assert!(!damaged.plan().is_verified());
        let err = damaged.apply(&options, &FakeRunner::new()).unwrap_err();
        assert!(matches!(err, Error::VerificationFailed { issue_count: 1 }));

        let error = err.to_string();
        assert!(
            error.contains("failed checksum verification"),
            "got: {error}"
        );
        assert_eq!(
            fs::read_dir(target.path()).unwrap().count(),
            0,
            "a failed verification must not write anything"
        );
    }

    #[test]
    fn disabled_steps_are_not_attempted() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let mut options = options(&archive, target.path());
        options.selection = Selection::none();

        let prepared = prepare(&options).unwrap();
        let runner = FakeRunner::new();
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(report.apps, StepStatus::Disabled);
        assert_eq!(report.wifi, StepStatus::Disabled);
        assert!(runner.calls().is_empty(), "no external command should run");
        assert_eq!(report.files_written, 2, "files are still restored");
    }

    #[test]
    fn one_bad_wifi_profile_does_not_stop_the_rest() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();
        // Both `user=all` and `user=current` fail on the corrupt profile; winget still runs.
        let runner = FakeRunner::new()
            .ok(WLAN_INTERFACE_OUT)
            .fail(1, "The profile is not valid.")
            .fail(1, "The profile is not valid.")
            .ok("v1.29.279.0")
            .ok("");
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(report.wifi_failures.len(), 1);
        assert!(report.wifi_failures[0].starts_with("Home:"));
        assert!(matches!(report.wifi, StepStatus::Skipped(_)));

        // Files and apps were unaffected by the Wi-Fi failure.
        assert_eq!(report.files_written, 2);
        assert!(report.apps.is_done());
    }

    #[test]
    fn restore_wifi_succeeds_via_current_user_fallback_when_non_elevated() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();
        // `user=all` denied, `user=current` succeeds, then winget runs.
        let runner = FakeRunner::new()
            .ok(WLAN_INTERFACE_OUT)
            .fail(1, "Access is denied.")
            .ok("")
            .ok("v1.29.279.0")
            .ok("");
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(report.wifi_failures, [] as [String; 0]);
        assert_eq!(report.wifi, StepStatus::Done("1 of 1 profiles".to_string()));
    }

    #[test]
    fn restore_survives_a_machine_without_winget() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();
        let runner = FakeRunner::new()
            .ok(WLAN_INTERFACE_OUT)
            .ok("") // netsh add profile
            .fail(9009, "'winget' is not recognized");
        let report = prepared.apply(&options, &runner).unwrap();

        assert!(matches!(report.apps, StepStatus::Skipped(_)));
        assert!(report.apps.detail().contains("not available"));
        assert_eq!(report.files_written, 2, "files still restored");
    }

    #[test]
    fn restore_skips_wifi_cleanly_on_a_machine_without_a_wireless_adapter() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());

        let prepared = prepare(&options).unwrap();
        let runner = FakeRunner::new()
            .ok("There is no wireless interface on the system.\r\n")
            .ok("v1.29.279.0")
            .ok("");
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(
            report.wifi,
            StepStatus::Skipped("no wireless adapter on this machine".to_string())
        );
        assert!(
            report.wifi_failures.is_empty(),
            "missing hardware must skip cleanly without failure errors"
        );
        assert_eq!(report.files_written, 2);
        assert!(report.apps.is_done());
    }

    const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

    /// Captures an archive that also carries a wallpaper.
    fn archive_with_wallpaper() -> (TempDir, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let documents = home.path().join("Documents");
        fs::create_dir_all(&documents).unwrap();
        fs::write(documents.join("notes.txt"), b"abc").unwrap();

        let paper = home.path().join("current.png");
        fs::write(&paper, PNG).unwrap();

        let archive = home.path().join("backup.lmg");
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .ok_writing(
                &format!("    WallPaper    REG_SZ    {}\r\n", paper.display()),
                |_| {},
            );

        capture::run(
            &CaptureOptions {
                archive_path: archive.clone(),
                directories: vec![documents],
                selection: Selection {
                    wallpaper: true,
                    ..Selection::none()
                },
                folder_names: BTreeMap::new(),
            },
            &runner,
        )
        .unwrap();

        (home, archive)
    }

    #[test]
    fn plans_and_restores_the_wallpaper() {
        let (_home, archive) = archive_with_wallpaper();
        let target = tempfile::tempdir().unwrap();

        let mut options = options(&archive, target.path());
        options.selection = Selection {
            wallpaper: true,
            ..Selection::none()
        };

        let prepared = prepare(&options).unwrap();

        // Planned somewhere permanent under the destination, not a temp dir.
        let planned = prepared
            .plan()
            .wallpaper
            .clone()
            .expect("no wallpaper planned");
        assert_eq!(
            planned,
            target
                .path()
                .join("Pictures")
                .join("Lemmigrate")
                .join("wallpaper.png")
        );

        // `reg add`, then the rundll32 refresh.
        let runner = FakeRunner::new().ok("").ok("");
        let report = prepared.apply(&options, &runner).unwrap();

        assert!(report.wallpaper.is_done());
        assert_eq!(fs::read(&planned).unwrap(), PNG);
        assert!(
            runner.command_lines()[0].contains("/v WallPaper"),
            "unexpected: {:?}",
            runner.command_lines()
        );
    }

    #[test]
    fn an_archive_without_a_wallpaper_plans_none() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let mut options = options(&archive, target.path());
        options.selection.wallpaper = true;

        let prepared = prepare(&options).unwrap();

        assert_eq!(prepared.plan().wallpaper, None);
        assert_eq!(
            prepared
                .apply(
                    &options,
                    &FakeRunner::new()
                        .ok(WLAN_INTERFACE_OUT)
                        .ok("")
                        .ok("v1")
                        .ok("")
                )
                .unwrap()
                .wallpaper,
            StepStatus::Skipped("the archive has no wallpaper".to_string())
        );
    }

    #[test]
    fn wallpaper_can_be_declined_on_restore() {
        let (_home, archive) = archive_with_wallpaper();
        let target = tempfile::tempdir().unwrap();

        let mut options = options(&archive, target.path());
        options.selection = Selection::none();

        let prepared = prepare(&options).unwrap();
        let runner = FakeRunner::new();
        let report = prepared.apply(&options, &runner).unwrap();

        assert_eq!(report.wallpaper, StepStatus::Disabled);
        assert!(
            runner.calls().is_empty(),
            "the registry must not be touched: {:?}",
            runner.command_lines()
        );
        assert!(!target.path().join("Pictures").exists());
    }

    #[test]
    fn rejects_a_file_that_is_not_an_archive() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("backup.lmg");
        fs::write(&fake, "bukan arsip").unwrap();

        assert!(prepare(&options(&fake, dir.path())).is_err());
    }

    #[test]
    fn prepare_and_apply_stream_ordered_progress_phases() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();
        let options = options(&archive, target.path());
        let phases = std::sync::Mutex::new(Vec::new());
        let cancel = CancelToken::new();

        let record = |event: &ProgressEvent| {
            let mut guard = phases.lock().unwrap();
            if guard.last() != Some(&event.phase) {
                guard.push(event.phase);
            }
        };

        let prepared = prepare_with_progress(&options, &record, &cancel).unwrap();
        let runner = FakeRunner::new()
            .ok(WLAN_INTERFACE_OUT)
            .ok("")
            .ok("v1.29.279.0")
            .ok("");
        let report = prepared
            .apply_with_progress(&options, &runner, &record, &cancel)
            .unwrap();

        assert_eq!(report.files_written, 2);
        assert_eq!(
            *phases.lock().unwrap(),
            vec![
                ProgressPhase::ExtractingArchive,
                ProgressPhase::VerifyingChecksums,
                ProgressPhase::RestoringFiles,
                ProgressPhase::RestoringWifi,
                ProgressPhase::RestoringApps,
                ProgressPhase::Completed,
            ]
        );
    }

    #[test]
    fn redirects_broken_target_folder_to_lemmigrate_restored_without_aborting() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();

        // Simulate `C:\Users\ASUS\Documents` blocked by a broken path/file collision
        // or pointing to a non-existent drive in `folder_targets`.
        fs::write(target.path().join("Documents"), b"broken blocker").unwrap();

        let mut opts = options(&archive, target.path());
        opts.selection = Selection::none();
        opts.folder_targets
            .insert("Documents".to_string(), target.path().join("Documents"));

        let prepared = prepare(&opts).unwrap();
        assert_eq!(prepared.plan().redirected_folders.len(), 1);
        assert_eq!(prepared.plan().redirected_folders[0].folder, "Documents");

        let report = prepared.apply(&opts, &FakeRunner::new()).unwrap();
        assert_eq!(report.files_written, 2);
        assert_eq!(report.file_failures, [] as [SkippedFile; 0]);
        assert_eq!(
            fs::read_to_string(
                target
                    .path()
                    .join("Lemmigrate-Restored/Documents/notes.txt")
            )
            .unwrap(),
            "abc"
        );
    }

    #[test]
    fn redirects_orphaned_onedrive_shell_folder_to_local_user_folder() {
        let (_home, archive) = captured_archive();
        let target = tempfile::tempdir().unwrap();

        // Simulate an orphaned OneDrive KFM registry target (`%OneDrive%\Documents`
        // or rootless `\Documents`) while `<home>\Documents` is healthy.
        let mut opts = options(&archive, target.path());
        opts.selection = Selection::none();
        opts.folder_targets.insert(
            "Documents".to_string(),
            PathBuf::from(r"%OneDrive%\Documents"),
        );

        let prepared = prepare(&opts).unwrap();
        assert_eq!(prepared.plan().redirected_folders.len(), 1);
        assert_eq!(
            prepared.plan().redirected_folders[0].fallback_target,
            target.path().join("Documents")
        );

        let report = prepared.apply(&opts, &FakeRunner::new()).unwrap();
        assert_eq!(report.files_written, 2);
        assert_eq!(
            fs::read_to_string(target.path().join("Documents/notes.txt")).unwrap(),
            "abc"
        );
    }
}
