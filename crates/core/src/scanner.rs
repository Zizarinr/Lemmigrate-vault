//! Walks the user folders a capture was asked for, hashing each file in place.
//!
//! Nothing is copied here. The scan produces the manifest entries *and* the
//! archive entry list, so [`crate::packager::pack_entries`] can stream the
//! originals straight into the `.lmg`.
//!
//! Unreadable files are reported, never fatal. On a live Windows desktop
//! something is always locked — Outlook's `.ost`, a running VM disk, a
//! half-synced `OneDrive` placeholder — and losing the whole capture to one of
//! them would make the tool useless.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::{Error, Result};
use crate::hasher;
use crate::manifest::{self, Manifest};
use crate::packager::ArchiveEntry;
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};

/// Top-level directory inside the archive that holds user files (SPEC.md §4).
pub const FILES_PREFIX: &str = "files";

/// Standard Windows user profile folders captured by default when the user does
/// not supply an explicit `--dirs` list — mirroring the user-account folder set
/// migrated by macOS Migration Assistant.
pub const DEFAULT_USER_DIRS: [&str; 6] = [
    "Documents",
    "Desktop",
    "Pictures",
    "Music",
    "Videos",
    "Downloads",
];

/// A file that will go into the archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedFile {
    /// Where it goes inside the archive, e.g. `files/Documents/notes.txt`.
    pub archive_path: String,
    /// Where it lives on the source machine right now.
    pub source: PathBuf,
    /// Lowercase hex SHA-256 digest of the file.
    pub sha256: String,
    /// Uncompressed size in bytes.
    pub bytes: u64,
}

/// A file that could not be read, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    /// Source path on disk that could not be migrated.
    pub source: PathBuf,
    /// Human-readable reason (e.g. `"Access is denied."`).
    pub reason: String,
}

/// The result of scanning one or more directories.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scan {
    /// Readable regular files hashed in place.
    pub files: Vec<ScannedFile>,
    /// Unreadable files, directories, or symbolic links skipped during traversal.
    pub skipped: Vec<SkippedFile>,
}

impl Scan {
    /// Total size of the readable files found, in bytes.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.bytes).sum()
    }

    /// Records every scanned file in `manifest`.
    ///
    /// # Errors
    ///
    /// Returns an error if any recorded archive path or digest is invalid.
    pub fn record_in(&self, manifest: &mut Manifest) -> Result<()> {
        for file in &self.files {
            manifest.push_entry(&file.archive_path, &file.sha256)?;
        }
        Ok(())
    }

    /// The archive entries for [`crate::packager::pack_entries`].
    #[must_use]
    pub fn archive_entries(&self) -> Vec<ArchiveEntry> {
        self.files
            .iter()
            .map(|file| ArchiveEntry::new(&file.archive_path, &file.source))
            .collect()
    }
}

/// A discovered file queued for SHA-256 hashing.
struct PendingFile {
    archive_path: String,
    source: PathBuf,
    bytes: u64,
}

/// Scans several directories into one [`Scan`].
///
/// Each directory keeps its own leaf name inside the archive, so
/// `C:\Users\me\Documents` becomes `files/Documents/...`.
///
/// # Errors
///
/// Returns [`Error::UnsafeArchivePath`] if a directory has no leaf name (such
/// as a drive root `D:\`), or [`Error::NotADirectory`] if any listed path is not
/// a directory.
pub fn scan_all(directories: &[PathBuf]) -> Result<Scan> {
    scan_all_with_progress(directories, &NoopProgress, &CancelToken::new())
}

/// Scans several directories with real-time [`ProgressPhase::ScanningFiles`]
/// updates and cooperative cancellation.
///
/// Performs a fast metadata walk first so every emitted progress event carries
/// accurate `(items_total, bytes_total)` denominators for determinate UI
/// progress bars.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::UnsafeArchivePath`] if a directory lacks a leaf name, or
/// [`Error::NotADirectory`] if any listed path is not a directory.
pub fn scan_all_with_progress(
    directories: &[PathBuf],
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Scan> {
    let mut named = Vec::with_capacity(directories.len());
    for directory in directories {
        let name = directory
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| Error::UnsafeArchivePath {
                detail: format!("cannot derive a folder name for `{}`", directory.display()),
            })?;
        named.push((name, directory.clone()));
    }
    scan_named_with_progress(&named, sink, cancel)
}

/// Scans several `(canonical_archive_name, source_path)` pairs into one [`Scan`].
///
/// Allows relocated Windows Known Folders (such as `C:\Users\ASUS\OneDrive\Dokumen`
/// or `E:\Videos`) to be stored under their canonical archive prefixes
/// (`files/Documents/...`, `files/Videos/...`) so cross-machine restores map
/// cleanly onto the target PC's folder layout.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::UnsafeArchivePath`] if any `archive_name` is empty or unsafe, or
/// [`Error::NotADirectory`] if any `source_path` is not a directory.
pub fn scan_named_with_progress(
    directories: &[(String, PathBuf)],
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Scan> {
    let mut pending = Vec::new();
    let mut skipped = Vec::new();

    for (name, directory) in directories {
        cancel.check()?;
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(Error::UnsafeArchivePath {
                detail: format!("empty archive folder name for `{}`", directory.display()),
            });
        }
        let prefix = manifest::normalize_archive_path(&Path::new(FILES_PREFIX).join(trimmed))?;
        collect_pending(directory, &prefix, &mut pending, &mut skipped, cancel)?;
    }

    hash_pending(pending, skipped, sink, cancel)
}

/// Hashes every file under `source`, mapping each to `<archive_prefix>/<rest>`.
///
/// A missing `source` is an error — it almost always means a mistyped
/// `--dirs` — but an unreadable file *inside* it is only recorded as skipped.
///
/// # Errors
///
/// Returns [`Error::NotADirectory`] if `source` does not exist or is not a
/// directory, or [`Error::UnsafeArchivePath`] if `archive_prefix` is unsafe.
pub fn scan(source: &Path, archive_prefix: &str) -> Result<Scan> {
    scan_with_progress(source, archive_prefix, &NoopProgress, &CancelToken::new())
}

/// Hashes every file under `source` while streaming [`ProgressPhase::ScanningFiles`]
/// events and checking `cancel`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::NotADirectory`] if `source` is not a directory, or
/// [`Error::UnsafeArchivePath`] if `archive_prefix` is unsafe.
pub fn scan_with_progress(
    source: &Path,
    archive_prefix: &str,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Scan> {
    let mut pending = Vec::new();
    let mut skipped = Vec::new();
    collect_pending(source, archive_prefix, &mut pending, &mut skipped, cancel)?;
    hash_pending(pending, skipped, sink, cancel)
}

fn collect_pending(
    source: &Path,
    archive_prefix: &str,
    pending: &mut Vec<PendingFile>,
    skipped: &mut Vec<SkippedFile>,
    cancel: &CancelToken,
) -> Result<()> {
    if !source.is_dir() {
        return Err(Error::NotADirectory {
            path: source.to_path_buf(),
        });
    }

    for entry in WalkDir::new(source).min_depth(1).sort_by_file_name() {
        cancel.check()?;
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                // A directory we cannot list, usually an ACL we do not hold.
                skipped.push(SkippedFile {
                    source: error.path().unwrap_or(source).to_path_buf(),
                    reason: unreadable_reason(&error),
                });
                continue;
            }
        };

        if !entry.file_type().is_file() {
            // Directories are implied by their contents; symlinks and device
            // nodes are not migratable as data.
            if entry.file_type().is_symlink() {
                skipped.push(SkippedFile {
                    source: entry.path().to_path_buf(),
                    reason: "symbolic links are not migrated".to_string(),
                });
            }
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(source)
            .map_err(|_| Error::UnsafeArchivePath {
                detail: "walked outside the scanned directory".to_string(),
            })?;
        let archive_path =
            manifest::normalize_archive_path(&Path::new(archive_prefix).join(relative))?;

        match entry.metadata() {
            Ok(metadata) => pending.push(PendingFile {
                archive_path,
                source: entry.path().to_path_buf(),
                bytes: metadata.len(),
            }),
            Err(error) => skipped.push(SkippedFile {
                source: entry.path().to_path_buf(),
                reason: unreadable_reason(&error),
            }),
        }
    }

    Ok(())
}

fn hash_pending(
    pending: Vec<PendingFile>,
    mut skipped: Vec<SkippedFile>,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Scan> {
    let total_items = pending.len();
    let total_bytes: u64 = pending.iter().map(|item| item.bytes).sum();

    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::ScanningFiles).with_totals(total_items, total_bytes),
    );

    let mut files = Vec::with_capacity(total_items);
    let mut bytes_done = 0u64;

    for (index, item) in pending.into_iter().enumerate() {
        cancel.check()?;
        match hasher::hash_file_with_cancel(&item.source, cancel) {
            Ok(sha256) => {
                bytes_done += item.bytes;
                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::ScanningFiles)
                        .with_totals(total_items, total_bytes)
                        .with_done(index + 1, bytes_done)
                        .with_item(&item.archive_path),
                );
                files.push(ScannedFile {
                    archive_path: item.archive_path,
                    source: item.source,
                    sha256,
                    bytes: item.bytes,
                });
            }
            Err(error) if error.is_cancelled() => return Err(error),
            Err(error) => {
                bytes_done += item.bytes;
                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::ScanningFiles)
                        .with_totals(total_items, total_bytes)
                        .with_done(index + 1, bytes_done)
                        .with_item(&item.archive_path),
                );
                skipped.push(SkippedFile {
                    source: item.source,
                    // The root cause ("Access is denied") is what the user needs.
                    reason: error.root_cause_message(),
                });
            }
        }
    }

    Ok(Scan { files, skipped })
}

fn unreadable_reason(error: &walkdir::Error) -> String {
    error
        .io_error()
        .map_or_else(|| error.to_string(), ToString::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::sync::Mutex;

    use tempfile::TempDir;

    const NOTES_DIGEST: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    /// A `Documents`-shaped tree with a nested subfolder.
    fn documents() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Documents");

        fs::create_dir_all(root.join("Kuliah")).unwrap();
        fs::write(root.join("notes.txt"), b"abc").unwrap();
        fs::write(root.join("Kuliah").join("skripsi.docx"), b"bab satu").unwrap();

        dir
    }

    #[test]
    fn hashes_every_file_without_copying_it() {
        let dir = documents();
        let source = dir.path().join("Documents");

        let scan = scan(&source, "files/Documents").unwrap();

        assert_eq!(scan.files.len(), 2);
        assert_eq!(scan.skipped, [] as [SkippedFile; 0]);

        // Sources still point at the originals — nothing was duplicated.
        assert!(
            scan.files
                .iter()
                .all(|file| file.source.starts_with(&source))
        );

        let notes = scan
            .files
            .iter()
            .find(|file| file.archive_path == "files/Documents/notes.txt")
            .expect("notes.txt missing");
        assert_eq!(notes.sha256, NOTES_DIGEST);
        assert_eq!(notes.bytes, 3);
    }

    #[test]
    fn emits_determinate_scanning_progress_and_respects_cancellation() {
        let dir = documents();
        let events: Mutex<Vec<ProgressEvent>> = Mutex::new(Vec::new());
        let cancel = CancelToken::new();

        let scan = scan_all_with_progress(
            &[dir.path().join("Documents")],
            &|event: &ProgressEvent| events.lock().unwrap().push(event.clone()),
            &cancel,
        )
        .unwrap();

        assert_eq!(scan.files.len(), 2);
        let recorded = events.lock().unwrap();
        // Initial 0/2 event + 2 per-file completion events.
        assert_eq!(recorded.len(), 3);
        assert_eq!(recorded[0].items_total, Some(2));
        assert_eq!(recorded[0].bytes_total, Some(11));
        assert_eq!(recorded[2].items_done, 2);
        assert_eq!(recorded[2].bytes_done, 11);

        // Now verify mid-scan cancellation aborts cleanly.
        let abort_token = CancelToken::new();
        let err = scan_all_with_progress(
            &[dir.path().join("Documents")],
            &|event: &ProgressEvent| {
                if event.items_done == 1 {
                    abort_token.cancel();
                }
            },
            &abort_token,
        )
        .unwrap_err();
        assert!(err.is_cancelled());
    }

    #[test]
    fn maps_nested_paths_with_forward_slashes() {
        let dir = documents();

        let scan = scan(&dir.path().join("Documents"), "files/Documents").unwrap();
        let mut paths: Vec<&str> = scan
            .files
            .iter()
            .map(|file| file.archive_path.as_str())
            .collect();
        paths.sort_unstable();

        assert_eq!(
            paths,
            vec![
                "files/Documents/Kuliah/skripsi.docx",
                "files/Documents/notes.txt"
            ]
        );
    }

    #[test]
    fn totals_the_bytes_found() {
        let dir = documents();

        let scan = scan(&dir.path().join("Documents"), "files/Documents").unwrap();

        assert_eq!(scan.total_bytes(), 3 + 8);
    }

    #[test]
    fn rejects_a_missing_directory() {
        let dir = tempfile::tempdir().unwrap();

        let err = scan(&dir.path().join("Absent"), "files/Absent").unwrap_err();

        assert!(matches!(err, Error::NotADirectory { .. }));
        assert!(
            err.to_string().contains("is not a directory"),
            "unexpected: {err}"
        );
    }

    #[test]
    fn scans_several_directories_under_their_own_names() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Documents", "Desktop"] {
            fs::create_dir_all(dir.path().join(name)).unwrap();
            fs::write(dir.path().join(name).join("a.txt"), b"abc").unwrap();
        }

        let scan = scan_all(&[dir.path().join("Documents"), dir.path().join("Desktop")]).unwrap();

        let mut paths: Vec<&str> = scan
            .files
            .iter()
            .map(|file| file.archive_path.as_str())
            .collect();
        paths.sort_unstable();

        assert_eq!(paths, vec!["files/Desktop/a.txt", "files/Documents/a.txt"]);
    }

    #[test]
    fn records_itself_into_a_manifest() {
        let dir = documents();
        let scan = scan(&dir.path().join("Documents"), "files/Documents").unwrap();

        let mut manifest = Manifest::new("Windows 11");
        scan.record_in(&mut manifest).unwrap();

        assert_eq!(manifest.files.len(), 2);
        assert_eq!(
            manifest.entry("files/Documents/notes.txt").unwrap().sha256,
            NOTES_DIGEST
        );
    }

    #[test]
    fn produces_archive_entries_pointing_at_the_originals() {
        let dir = documents();
        let source = dir.path().join("Documents");
        let scan = scan(&source, "files/Documents").unwrap();

        let entries = scan.archive_entries();

        assert_eq!(entries.len(), 2);
        assert!(
            entries
                .iter()
                .any(|entry| entry.archive_path == "files/Documents/notes.txt"
                    && entry.source == source.join("notes.txt"))
        );
    }

    #[test]
    fn an_empty_directory_scans_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Empty")).unwrap();

        let scan = scan(&dir.path().join("Empty"), "files/Empty").unwrap();

        assert_eq!(scan.files, [] as [ScannedFile; 0]);
        assert_eq!(scan.total_bytes(), 0);
    }

    #[test]
    fn empty_subdirectories_are_not_reported_as_skipped() {
        let dir = documents();
        fs::create_dir(dir.path().join("Documents").join("Kosong")).unwrap();

        let scan = scan(&dir.path().join("Documents"), "files/Documents").unwrap();

        assert_eq!(scan.files.len(), 2);
        assert_eq!(scan.skipped, [] as [SkippedFile; 0]);
    }
}
