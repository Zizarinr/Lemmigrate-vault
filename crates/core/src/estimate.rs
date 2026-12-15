//! Fast pre-capture machine discovery and folder size estimation.
//!
//! Modelled on the *"Select the information to transfer"* screen of macOS
//! Migration Assistant: before starting a potentially multi-gigabyte capture,
//! the user needs an immediate breakdown of available categories (`winget`,
//! saved Wi-Fi networks, desktop wallpaper) and the file count and byte size of
//! each user folder.
//!
//! Unlike [`crate::scanner::scan`], functions here inspect filesystem metadata
//! (`stat`) without reading or SHA-256 hashing file contents, allowing tens of
//! thousands of files to be sized in milliseconds.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::Result;
use crate::process::CommandRunner;
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
use crate::scanner::DEFAULT_USER_DIRS;
use crate::{KnownFolders, capture, elevation, wallpaper, wifi, winget};

/// Metadata-only size summary of a single candidate user folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEstimate {
    /// Leaf folder name (e.g. `"Documents"`), or full path string if rootless.
    pub name: String,
    /// Full path on the source filesystem.
    pub path: PathBuf,
    /// Whether `path` currently exists as a directory.
    pub exists: bool,
    /// Number of readable regular files inside `path`.
    pub files: usize,
    /// Total uncompressed size of those regular files, in bytes.
    pub bytes: u64,
    /// Count of unreadable entries or symbolic links skipped during traversal.
    pub skipped: usize,
}

/// Complete pre-capture discovery snapshot of a source Windows machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceEstimate {
    /// Human-readable source OS label (e.g. `"Windows 11 (build 26200)"`).
    pub source_os: String,
    /// Whether the current process holds an elevated Administrator token.
    pub is_elevated: bool,
    /// Whether `winget` is installed and callable.
    pub winget_available: bool,
    /// Whether Windows reports at least one wireless network adapter (`wlansvc` + WLAN NIC).
    pub wifi_available: bool,
    /// Names of saved Wi-Fi profiles (queried via `netsh wlan show profiles`
    /// without exporting plaintext passwords).
    pub wifi_profiles: Vec<String>,
    /// Current desktop wallpaper path, if set and present on disk.
    pub wallpaper_path: Option<PathBuf>,
    /// Size of `wallpaper_path` in bytes, or `0` when absent.
    pub wallpaper_bytes: u64,
    /// Per-folder size estimates in the order requested.
    pub folders: Vec<FolderEstimate>,
    /// Total regular user files across all existing `folders`.
    pub total_files: usize,
    /// Total uncompressed bytes across all existing `folders` plus `wallpaper_bytes`.
    pub total_bytes: u64,
}

/// Returns the standard 6 user profile folder paths under `home`
/// (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`).
///
/// # Examples
///
/// ```
/// use std::path::Path;
/// use lemmigrate_core::estimate::standard_profile_paths;
///
/// let paths = standard_profile_paths(Path::new(r"C:\Users\ziaza"));
/// assert_eq!(paths.len(), 6);
/// assert!(paths[0].ends_with("Documents"));
/// ```
#[must_use]
pub fn standard_profile_paths(home: &Path) -> Vec<PathBuf> {
    DEFAULT_USER_DIRS
        .iter()
        .map(|name| home.join(name))
        .collect()
}

/// Resolves the 6 standard user folders `(canonical_name, actual_path)` on a
/// live Windows host by consulting `User Shell Folders` (handling `OneDrive` KFM
/// and secondary-drive relocations) with fallback to `<home>\<Name>`.
#[must_use]
pub fn standard_named_profile_paths(
    home: &Path,
    runner: &dyn CommandRunner,
) -> Vec<(String, PathBuf)> {
    KnownFolders::resolve_for_source(home, runner).ordered_paths()
}

/// Estimates the file count and byte size of one directory via metadata only.
///
/// A non-existent directory is reported with `exists: false` and zero counts
/// rather than failing, so a GUI wizard can probe every standard profile folder
/// in one batch.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] only when using the cancellable variant.
pub fn estimate_folder(path: &Path) -> Result<FolderEstimate> {
    estimate_folder_with_cancel(path, &CancelToken::new())
}

/// Estimates one directory while checking `cancel` during directory traversal.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered mid-walk.
pub fn estimate_folder_with_cancel(path: &Path, cancel: &CancelToken) -> Result<FolderEstimate> {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |leaf| leaf.to_string_lossy().into_owned(),
    );
    estimate_named_folder_with_cancel(&name, path, cancel)
}

/// Estimates one directory under an explicit `display_name` (such as
/// `"Documents"` for a folder relocated to `OneDrive\Dokumen`).
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered mid-walk.
pub fn estimate_named_folder_with_cancel(
    display_name: &str,
    path: &Path,
    cancel: &CancelToken,
) -> Result<FolderEstimate> {
    cancel.check()?;
    let name = display_name.to_string();

    if !crate::known_folders::is_healthy_existing_dir(path) {
        return Ok(FolderEstimate {
            name,
            path: path.to_path_buf(),
            exists: false,
            files: 0,
            bytes: 0,
            skipped: 0,
        });
    }

    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut skipped = 0usize;

    for entry in WalkDir::new(path).min_depth(1) {
        cancel.check()?;
        let Ok(entry) = entry else {
            skipped += 1;
            continue;
        };

        if entry.file_type().is_dir() {
            continue;
        }

        if !entry.file_type().is_file() {
            skipped += 1;
            continue;
        }

        match entry.metadata() {
            Ok(metadata) => {
                files += 1;
                bytes += metadata.len();
            }
            Err(_) => skipped += 1,
        }
    }

    Ok(FolderEstimate {
        name,
        path: path.to_path_buf(),
        exists: true,
        files,
        bytes,
        skipped,
    })
}

/// Probes the source machine's migratable categories and sizes `directories`.
///
/// # Errors
///
/// Returns an error only if cooperative cancellation is triggered in the
/// `_with_progress` variant.
pub fn estimate_source(
    directories: &[PathBuf],
    runner: &dyn CommandRunner,
) -> Result<SourceEstimate> {
    estimate_source_with_progress(directories, runner, &NoopProgress, &CancelToken::new())
}

/// Probes the source machine's migratable categories and sizes `directories`,
/// streaming [`ProgressPhase::Estimating`] updates and respecting `cancel`.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered.
pub fn estimate_source_with_progress(
    directories: &[PathBuf],
    runner: &dyn CommandRunner,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<SourceEstimate> {
    let named: Vec<(String, PathBuf)> = directories
        .iter()
        .map(|dir| {
            let name = dir.file_name().map_or_else(
                || dir.display().to_string(),
                |leaf| leaf.to_string_lossy().into_owned(),
            );
            (name, dir.clone())
        })
        .collect();
    estimate_named_source_with_progress(&named, runner, sink, cancel)
}

/// Probes the source machine's migratable categories and sizes explicitly named
/// `(canonical_name, actual_path)` directory pairs.
///
/// # Errors
///
/// Returns [`crate::Error::Cancelled`] if `cancel` is triggered.
pub fn estimate_named_source_with_progress(
    directories: &[(String, PathBuf)],
    runner: &dyn CommandRunner,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<SourceEstimate> {
    cancel.check()?;
    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::Estimating).with_totals(directories.len(), 0),
    );

    let source_os = capture::detect_source_os(runner);
    let is_elevated = elevation::is_elevated(runner);
    let winget_available = winget::is_available(runner);
    let wifi_available = wifi::is_available(runner);
    let wifi_profiles = if wifi_available {
        wifi::list_saved_profiles(runner).unwrap_or_default()
    } else {
        Vec::new()
    };

    let (wallpaper_path, wallpaper_bytes) = match wallpaper::current_path(runner) {
        Ok(Some(path)) if path.is_file() => {
            let size = fs::metadata(&path).map_or(0, |meta| meta.len());
            (Some(path), size)
        }
        _ => (None, 0),
    };

    let mut folders = Vec::with_capacity(directories.len());
    let mut total_files = 0usize;
    let mut folder_bytes = 0u64;

    for (index, (display_name, dir)) in directories.iter().enumerate() {
        let estimate = estimate_named_folder_with_cancel(display_name, dir, cancel)?;
        total_files += estimate.files;
        folder_bytes += estimate.bytes;

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::Estimating)
                .with_totals(directories.len(), 0)
                .with_done(index + 1, folder_bytes)
                .with_item(&estimate.name),
        );
        folders.push(estimate);
    }

    sink.on_progress(&ProgressEvent::phase(ProgressPhase::Completed));

    Ok(SourceEstimate {
        source_os,
        is_elevated,
        winget_available,
        wifi_available,
        wifi_profiles,
        wallpaper_path,
        wallpaper_bytes,
        folders,
        total_files,
        total_bytes: folder_bytes + wallpaper_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::process::testing::FakeRunner;

    #[test]
    fn estimates_existing_and_absent_folders_without_failing() {
        let home = tempfile::tempdir().unwrap();
        let docs = home.path().join("Documents");
        fs::create_dir_all(docs.join("Sub")).unwrap();
        fs::write(docs.join("a.txt"), b"12345").unwrap();
        fs::write(docs.join("Sub/b.txt"), b"1234567").unwrap();

        let existing = estimate_folder(&docs).unwrap();
        assert!(existing.exists);
        assert_eq!(existing.name, "Documents");
        assert_eq!(existing.files, 2);
        assert_eq!(existing.bytes, 12);
        assert_eq!(existing.skipped, 0);

        let absent = estimate_folder(&home.path().join("Music")).unwrap();
        assert!(!absent.exists);
        assert_eq!(absent.files, 0);
        assert_eq!(absent.bytes, 0);
    }

    #[test]
    fn estimate_source_summarizes_os_categories_and_folder_totals() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("Documents")).unwrap();
        fs::write(home.path().join("Documents/notes.txt"), b"hello").unwrap();

        let paper = home.path().join("wall.png");
        fs::write(&paper, b"12345678").unwrap();

        // Sequence: `cmd /c ver`, `net session`, `winget --version`,
        // `netsh wlan show interfaces`, `netsh wlan show profiles`, `reg query ... WallPaper`.
        let runner = FakeRunner::new()
            .ok("Microsoft Windows [Version 10.0.26200.7171]")
            .fail(2, "Access is denied.")
            .ok("v1.9.25180")
            .ok("    GUID                   : 4961bc89-298f-4834-85bd-c5f9f4fbdf9c\r\n")
            .ok("    All User Profile     : HomeWiFi\r\n    All User Profile     : Office\r\n")
            .ok(&format!(
                "    WallPaper    REG_SZ    {}\r\n",
                paper.display()
            ));

        let dirs = vec![home.path().join("Documents"), home.path().join("Music")];
        let summary = estimate_source(&dirs, &runner).unwrap();

        assert_eq!(summary.source_os, "Windows 11 (build 26200)");
        assert!(!summary.is_elevated);
        assert!(summary.winget_available);
        assert!(summary.wifi_available);
        assert_eq!(summary.wifi_profiles, vec!["HomeWiFi", "Office"]);
        assert_eq!(summary.wallpaper_path.as_deref(), Some(paper.as_path()));
        assert_eq!(summary.wallpaper_bytes, 8);
        assert_eq!(summary.total_files, 1);
        assert_eq!(summary.total_bytes, 5 + 8);
        assert_eq!(summary.folders.len(), 2);
        assert!(summary.folders[0].exists);
        assert!(!summary.folders[1].exists);
    }

    #[test]
    fn estimate_respects_cancellation() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("Documents")).unwrap();

        let token = CancelToken::new();
        token.cancel();

        let err = estimate_source_with_progress(
            &[home.path().join("Documents")],
            &FakeRunner::new(),
            &NoopProgress,
            &token,
        )
        .unwrap_err();
        assert!(err.is_cancelled());
    }
}
