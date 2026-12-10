//! Packs and unpacks the `.lmg` archive — a zstd-compressed tarball
//! (SPEC.md §4).
//!
//! Both directions stream, so a 100 GB `Documents` folder never has to fit in
//! memory or be staged twice.
//!
//! Two invariants the rest of the tool leans on:
//!
//! - `manifest.json` is always the **first** entry, so [`read_manifest`] can
//!   describe an archive after reading only its first few kilobytes.
//! - Extraction validates every archive path through
//!   [`manifest::normalize_archive_path`], so a hand-crafted `.lmg` cannot write
//!   outside the destination directory.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::error::{Error, Result, ResultExt as _};
use crate::manifest::{self, MANIFEST_FILE_NAME, Manifest};
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
use crate::winget;

/// Extension of a Lemmigrate archive.
pub const ARCHIVE_EXTENSION: &str = "lmg";

/// zstd level 3 — its default. Noticeably faster than the higher levels at a
/// compression ratio that is within a few percent of them for mixed user data.
const COMPRESSION_LEVEL: i32 = 3;

/// A `.lmg` opened for streaming reads: tar on top of zstd on top of a file.
/// `zstd::Decoder` supplies its own `BufReader`.
type ArchiveReader = tar::Archive<zstd::Decoder<'static, BufReader<File>>>;

/// What [`pack`] or [`pack_entries`] put into an archive.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PackSummary {
    /// Number of files written.
    pub files: usize,
    /// Total size of those files before compression.
    pub uncompressed_bytes: u64,
    /// Size of the resulting archive on disk.
    pub archive_bytes: u64,
    /// Entries that were not regular files (symlinks, devices) and so were
    /// left out. Surfaced rather than silently dropped.
    pub skipped: Vec<String>,
}

impl PackSummary {
    /// Compressed size as a fraction of the original, or `None` when nothing
    /// was packed.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "compression ratio is for human display; 52-bit f64 mantissa is ample"
    )]
    pub fn compression_ratio(&self) -> Option<f64> {
        (self.uncompressed_bytes > 0)
            .then(|| self.archive_bytes as f64 / self.uncompressed_bytes as f64)
    }
}

/// A file bound for the archive: where it lives now, and its path inside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    /// `/`-separated path inside the archive.
    pub archive_path: String,
    /// Where to read the bytes from.
    pub source: PathBuf,
}

impl ArchiveEntry {
    /// Creates a mapping from `source` on disk to `archive_path` inside the `.lmg`.
    #[must_use]
    pub fn new(archive_path: impl Into<String>, source: impl Into<PathBuf>) -> Self {
        Self {
            archive_path: archive_path.into(),
            source: source.into(),
        }
    }
}

/// Compresses everything under `staging_dir` into `archive_path`.
///
/// `staging_dir` must already contain a `manifest.json`: an archive without one
/// cannot be restored, and producing one silently would only surface as a
/// failure on the *new* machine.
///
/// # Errors
///
/// Returns [`Error::NotADirectory`] if `staging_dir` is not a directory,
/// [`Error::MissingManifest`] if it lacks `manifest.json`, or an I/O error if
/// writing or compressing the archive fails.
pub fn pack(staging_dir: &Path, archive_path: &Path) -> Result<PackSummary> {
    pack_with_progress(
        staging_dir,
        archive_path,
        &NoopProgress,
        &CancelToken::new(),
    )
}

/// Compresses everything under `staging_dir` into `archive_path`, emitting
/// [`ProgressPhase::PackingArchive`] events and removing any partial `.lmg` if
/// cancelled or interrupted.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::NotADirectory`] if `staging_dir` is not a directory,
/// [`Error::MissingManifest`] if `manifest.json` is missing, or an I/O error.
pub fn pack_with_progress(
    staging_dir: &Path,
    archive_path: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PackSummary> {
    match run_pack(staging_dir, archive_path, sink, cancel) {
        Err(err) if err.is_cancelled() => Err(err),
        other => {
            other.with_context(|| format!("failed to write archive `{}`", archive_path.display()))
        }
    }
}

fn run_pack(
    staging_dir: &Path,
    archive_path: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PackSummary> {
    cancel.check()?;
    if !staging_dir.is_dir() {
        return Err(Error::NotADirectory {
            path: staging_dir.to_path_buf(),
        });
    }
    if !staging_dir.join(MANIFEST_FILE_NAME).is_file() {
        return Err(Error::MissingManifest {
            detail: format!(
                "`{}` has no {MANIFEST_FILE_NAME}; refusing to build an unrestorable archive",
                staging_dir.display()
            ),
        });
    }

    let contents = collect_entries(staging_dir, cancel)?;

    write_archive(contents.files, contents.skipped, archive_path, sink, cancel)
}

/// Compresses an explicit list of files into `archive_path`.
///
/// Unlike [`pack`], the files stay where they are. Capture uses this to stream
/// the user's folders straight from their original locations: copying 100 GB of
/// `Documents` into a staging directory first would double the free space a
/// migration needs.
///
/// # Errors
///
/// Returns [`Error::MissingManifest`] if `entries` does not include
/// `manifest.json`, or an I/O error if reading any source file or writing the
/// archive fails.
pub fn pack_entries(entries: Vec<ArchiveEntry>, archive_path: &Path) -> Result<PackSummary> {
    pack_entries_with_progress(entries, archive_path, &NoopProgress, &CancelToken::new())
}

/// Compresses an explicit list of files into `archive_path` with real-time
/// [`ProgressPhase::PackingArchive`] events and safe partial-file cleanup on
/// cancellation or error.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::MissingManifest`] if `entries` lacks `manifest.json`, or an I/O error.
pub fn pack_entries_with_progress(
    entries: Vec<ArchiveEntry>,
    archive_path: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PackSummary> {
    match write_archive(entries, Vec::new(), archive_path, sink, cancel) {
        Err(err) if err.is_cancelled() => Err(err),
        other => {
            other.with_context(|| format!("failed to write archive `{}`", archive_path.display()))
        }
    }
}

fn write_archive(
    mut entries: Vec<ArchiveEntry>,
    skipped: Vec<String>,
    archive_path: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PackSummary> {
    cancel.check()?;
    if !entries
        .iter()
        .any(|entry| entry.archive_path == MANIFEST_FILE_NAME)
    {
        return Err(Error::MissingManifest {
            detail: format!(
                "refusing to build an unrestorable archive with no {MANIFEST_FILE_NAME}"
            ),
        });
    }

    // `manifest.json` leads, so it can be read without scanning the archive.
    entries.sort_by(|a, b| {
        let rank = |name: &str| u8::from(name != MANIFEST_FILE_NAME);
        rank(&a.archive_path)
            .cmp(&rank(&b.archive_path))
            .then_with(|| a.archive_path.cmp(&b.archive_path))
    });

    if let Some(parent) = archive_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create `{}`", parent.display()))?;
    }

    let result = write_archive_stream(&entries, skipped, archive_path, sink, cancel);
    if result.is_err() {
        // Never leave a half-written or cancelled `.lmg` on disk.
        let _ = fs::remove_file(archive_path);
    }
    result
}

fn write_archive_stream(
    entries: &[ArchiveEntry],
    skipped: Vec<String>,
    archive_path: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<PackSummary> {
    let sizes: Vec<u64> = entries
        .iter()
        .map(|entry| fs::metadata(&entry.source).map_or(0, |meta| meta.len()))
        .collect();
    let total_items = entries.len();
    let total_bytes: u64 = sizes.iter().sum();

    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::PackingArchive).with_totals(total_items, total_bytes),
    );

    let file = File::create(archive_path)
        .with_context(|| format!("failed to create `{}`", archive_path.display()))?;
    let encoder = zstd::Encoder::new(BufWriter::new(file), COMPRESSION_LEVEL)
        .context("failed to start zstd compression")?;
    let mut builder = tar::Builder::new(encoder);

    let mut summary = PackSummary {
        skipped,
        ..PackSummary::default()
    };

    for (entry, &entry_bytes) in entries.iter().zip(&sizes) {
        cancel.check()?;
        builder
            .append_path_with_name(&entry.source, &entry.archive_path)
            .with_context(|| {
                format!("failed to add `{}` to the archive", entry.source.display())
            })?;

        summary.files += 1;
        summary.uncompressed_bytes += entry_bytes;

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::PackingArchive)
                .with_totals(total_items, total_bytes)
                .with_done(summary.files, summary.uncompressed_bytes)
                .with_item(&entry.archive_path),
        );
    }

    cancel.check()?;

    // Finish the tar trailer, then the zstd frame, then the file buffer. Each
    // layer must be closed explicitly or the archive is silently truncated.
    let encoder = builder.into_inner().context("failed to finalize the tar")?;
    let writer = encoder.finish().context("failed to finalize compression")?;
    writer
        .into_inner()
        .map_err(std::io::IntoInnerError::into_error)
        .context("failed to flush the archive to disk")?
        .sync_all()
        .context("failed to sync the archive to disk")?;

    summary.archive_bytes = fs::metadata(archive_path)
        .with_context(|| format!("failed to stat `{}`", archive_path.display()))?
        .len();

    Ok(summary)
}

/// What a walk of the staging directory found.
struct StagingContents {
    files: Vec<ArchiveEntry>,
    /// Archive paths that are not regular files and so cannot be packed.
    skipped: Vec<String>,
}

fn collect_entries(staging_dir: &Path, cancel: &CancelToken) -> Result<StagingContents> {
    let mut files = Vec::new();
    let mut skipped = Vec::new();

    for entry in WalkDir::new(staging_dir).min_depth(1).sort_by_file_name() {
        cancel.check()?;
        let entry = entry.with_context(|| format!("failed to walk `{}`", staging_dir.display()))?;

        if entry.file_type().is_dir() {
            // Directories are implied by the files inside them.
            continue;
        }

        let relative =
            entry
                .path()
                .strip_prefix(staging_dir)
                .map_err(|_| Error::UnsafeArchivePath {
                    detail: "walked outside the staging directory".to_string(),
                })?;
        let archive_name = manifest::normalize_archive_path(relative)?;

        if entry.file_type().is_file() {
            files.push(ArchiveEntry::new(archive_name, entry.path()));
        } else {
            skipped.push(archive_name);
        }
    }

    Ok(StagingContents { files, skipped })
}

/// Extracts `archive_path` into `dest_dir`, returning the archive paths written.
///
/// Rejects the whole archive if any entry would escape `dest_dir`, rather than
/// skipping the entry: a `.lmg` that tries is not one to trust in part.
///
/// # Errors
///
/// Returns [`Error::UnsafeArchivePath`] if any entry escapes `dest_dir`, or an
/// I/O error if `archive_path` is unreadable, truncated, or not a valid `.lmg`.
pub fn unpack(archive_path: &Path, dest_dir: &Path) -> Result<Vec<String>> {
    unpack_with_progress(archive_path, dest_dir, &NoopProgress, &CancelToken::new())
}

/// Extracts `archive_path` into `dest_dir` while streaming
/// [`ProgressPhase::ExtractingArchive`] events and checking cooperative `cancel`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered,
/// [`Error::UnsafeArchivePath`] if any entry escapes `dest_dir`, or an I/O error.
pub fn unpack_with_progress(
    archive_path: &Path,
    dest_dir: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Vec<String>> {
    match run_unpack(archive_path, dest_dir, sink, cancel) {
        Err(err) if err.is_cancelled() => Err(err),
        other => {
            other.with_context(|| format!("failed to extract archive `{}`", archive_path.display()))
        }
    }
}

fn run_unpack(
    archive_path: &Path,
    dest_dir: &Path,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<Vec<String>> {
    cancel.check()?;
    fs::create_dir_all(dest_dir)
        .with_context(|| format!("failed to create `{}`", dest_dir.display()))?;

    sink.on_progress(&ProgressEvent::phase(ProgressPhase::ExtractingArchive));

    let mut archive = open_archive(archive_path)?;
    let mut written = Vec::new();
    let mut bytes_unpacked = 0u64;

    for entry in archive
        .entries()
        .context("failed to read archive entries")?
    {
        cancel.check()?;
        let mut entry = entry.context("failed to read an archive entry")?;
        let entry_size = entry.header().size().unwrap_or(0);

        let raw = entry
            .path()
            .context("archive entry has an unreadable path")?;
        let archive_name = manifest::normalize_archive_path(&raw)
            .context("refusing to extract an archive entry that escapes the destination")?;

        let destination = manifest::resolve_under(dest_dir, &archive_name);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create `{}`", parent.display()))?;
        }

        entry
            .unpack(&destination)
            .with_context(|| format!("failed to extract `{archive_name}`"))?;

        bytes_unpacked += entry_size;
        written.push(archive_name.clone());
        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::ExtractingArchive)
                .with_done(written.len(), bytes_unpacked)
                .with_item(archive_name),
        );
    }

    Ok(written)
}

/// Reads `manifest.json` out of an archive without extracting the rest.
///
/// Cheap by design: [`pack`] stores the manifest first, so this stops reading
/// as soon as it has it. Used by `lemmigrate inspect` and future GUI archive
/// previews.
///
/// # Errors
///
/// Returns [`Error::MissingManifest`] if the archive contains no `manifest.json`,
/// or an error if the archive or manifest JSON cannot be parsed or supported.
pub fn read_manifest(archive_path: &Path) -> Result<Manifest> {
    run_read_manifest(archive_path).with_context(|| {
        format!(
            "failed to read {MANIFEST_FILE_NAME} from `{}`",
            archive_path.display()
        )
    })
}

fn run_read_manifest(archive_path: &Path) -> Result<Manifest> {
    let mut archive = open_archive(archive_path)?;

    for entry in archive
        .entries()
        .context("failed to read archive entries")?
    {
        let mut entry = entry.context("failed to read an archive entry")?;

        let is_manifest = entry
            .path()
            .ok()
            .and_then(|path| manifest::normalize_archive_path(&path).ok())
            .is_some_and(|name| name == MANIFEST_FILE_NAME);

        if !is_manifest {
            continue;
        }

        let mut json = String::new();
        entry
            .read_to_string(&mut json)
            .context("failed to read the manifest from the archive")?;

        return Manifest::from_json(&json);
    }

    Err(Error::MissingManifest {
        detail: format!("the archive contains no {MANIFEST_FILE_NAME}"),
    })
}

/// Per-folder file count derived from an archive's `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSummary {
    /// Top-level user folder name under `files/` (e.g. `"Documents"`).
    pub name: String,
    /// Number of files recorded under that folder.
    pub file_count: usize,
}

/// Instant metadata overview of a `.lmg` archive produced without extracting
/// user files to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveSummary {
    /// Size of the `.lmg` file on disk, in bytes.
    pub archive_bytes: u64,
    /// Parsed root `manifest.json`.
    pub manifest: Manifest,
    /// Package identifiers from `apps/winget.json`, when present near the archive head.
    pub packages: Vec<String>,
    /// Number of Wi-Fi profile XML entries recorded under `settings/wifi/`.
    pub wifi_profile_count: usize,
    /// Wallpaper archive path (e.g. `"settings/wallpaper.png"`), if present.
    pub wallpaper_entry: Option<String>,
    /// Total number of user files under `files/`.
    pub user_file_count: usize,
    /// Breakdown of user files grouped by top-level folder name.
    pub folders: Vec<FolderSummary>,
}

/// Summarises a `.lmg` archive by streaming only its leading metadata headers
/// (`manifest.json` and, when adjacent, `apps/winget.json`), stopping before
/// the `files/` payload begins.
///
/// # Errors
///
/// Returns [`Error::MissingManifest`] if `manifest.json` is absent, or an error
/// if `archive_path` cannot be opened or its manifest is invalid.
pub fn inspect(archive_path: &Path) -> Result<ArchiveSummary> {
    run_inspect(archive_path)
        .with_context(|| format!("failed to inspect archive `{}`", archive_path.display()))
}

fn run_inspect(archive_path: &Path) -> Result<ArchiveSummary> {
    let archive_bytes = fs::metadata(archive_path)
        .with_context(|| format!("failed to stat `{}`", archive_path.display()))?
        .len();

    let mut archive = open_archive(archive_path)?;
    let mut found_manifest: Option<Manifest> = None;
    let mut packages: Vec<String> = Vec::new();

    for entry in archive
        .entries()
        .context("failed to read archive entries")?
    {
        let mut entry = entry.context("failed to read an archive entry")?;
        let Some(name) = entry
            .path()
            .ok()
            .and_then(|path| manifest::normalize_archive_path(&path).ok())
        else {
            continue;
        };

        if name == MANIFEST_FILE_NAME {
            let mut json = String::new();
            entry
                .read_to_string(&mut json)
                .context("failed to read the manifest from the archive")?;
            let parsed = Manifest::from_json(&json)?;
            let expects_apps = parsed.apps_included;
            found_manifest = Some(parsed);
            if !expects_apps {
                break;
            }
        } else if name == winget::ARCHIVE_PATH {
            let mut json = String::new();
            if entry.read_to_string(&mut json).is_ok()
                && let Ok(export) = winget::parse_export(&json)
            {
                packages = export
                    .package_ids()
                    .into_iter()
                    .map(ToString::to_string)
                    .collect();
            }
            if found_manifest.is_some() {
                break;
            }
        } else if found_manifest.is_some() && name.starts_with("files/") {
            // Never stream through potentially huge user payloads during `inspect`.
            break;
        }
    }

    let manifest = found_manifest.ok_or_else(|| Error::MissingManifest {
        detail: format!("the archive contains no {MANIFEST_FILE_NAME}"),
    })?;

    Ok(summarize_manifest(archive_bytes, manifest, packages))
}

fn summarize_manifest(
    archive_bytes: u64,
    manifest: Manifest,
    packages: Vec<String>,
) -> ArchiveSummary {
    let mut folder_map: BTreeMap<String, usize> = BTreeMap::new();
    let mut user_file_count = 0usize;
    let mut wifi_profile_count = 0usize;
    let mut wallpaper_entry = None;

    for file in &manifest.files {
        let path = file.relative_path.as_str();
        if let Some(rest) = path.strip_prefix("files/") {
            user_file_count += 1;
            let folder = rest.split('/').next().unwrap_or("(root)");
            *folder_map.entry(folder.to_string()).or_insert(0) += 1;
        } else if path.starts_with("settings/wifi/")
            && Path::new(path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        {
            wifi_profile_count += 1;
        } else if matches!(
            path,
            "settings/wallpaper.jpg" | "settings/wallpaper.png" | "settings/wallpaper.bmp"
        ) {
            wallpaper_entry = Some(path.to_string());
        }
    }

    let folders = folder_map
        .into_iter()
        .map(|(name, file_count)| FolderSummary { name, file_count })
        .collect();

    ArchiveSummary {
        archive_bytes,
        manifest,
        packages,
        wifi_profile_count,
        wallpaper_entry,
        user_file_count,
        folders,
    }
}

/// Lists the archive paths an archive holds, without extracting anything.
///
/// # Errors
///
/// Returns an error if `archive_path` cannot be opened or its tar stream is
/// malformed.
pub fn list_entries(archive_path: &Path) -> Result<Vec<String>> {
    let mut archive = open_archive(archive_path)?;
    let mut names = Vec::new();

    for entry in archive
        .entries()
        .context("failed to read archive entries")?
    {
        let entry = entry.context("failed to read an archive entry")?;
        let path = entry
            .path()
            .context("archive entry has an unreadable path")?;

        names.push(path.to_string_lossy().into_owned());
    }

    Ok(names)
}

/// Opens a `.lmg` as a streaming zstd-decompressed tar.
fn open_archive(archive_path: &Path) -> Result<ArchiveReader> {
    let file = File::open(archive_path)
        .with_context(|| format!("failed to open `{}`", archive_path.display()))?;

    let decoder = zstd::Decoder::new(file).with_context(|| {
        format!(
            "`{}` is not a zstd-compressed archive",
            archive_path.display()
        )
    })?;

    Ok(tar::Archive::new(decoder))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Write;

    use tempfile::TempDir;

    /// Renders the whole error context chain, the way the CLI reports it.
    fn chain(error: &Error) -> String {
        error.display_chain()
    }

    /// Builds a staging directory shaped like SPEC.md §4, with a manifest whose
    /// hashes actually match the files.
    fn staging() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        let files = [
            ("apps/winget.json", r#"{"Sources":[]}"#),
            ("files/Documents/notes.txt", "catatan penting"),
            ("files/Desktop/todo.md", "- migrasi laptop"),
            ("settings/wifi/Wi-Fi-Home.xml", "<WLANProfile/>"),
        ];

        let mut manifest = Manifest::new("Windows 11").with_apps(true).with_wifi(true);

        for (relative, contents) in files {
            let path = manifest::resolve_under(root, relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            manifest.add_file(relative, &path).unwrap();
        }

        manifest.write_to(&root.join(MANIFEST_FILE_NAME)).unwrap();
        dir
    }

    #[test]
    fn packs_every_file_and_reports_sizes() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        let summary = pack(staging.path(), &archive).unwrap();

        // Four payload files plus the manifest.
        assert_eq!(summary.files, 5);
        assert!(summary.uncompressed_bytes > 0);
        assert_eq!(summary.archive_bytes, fs::metadata(&archive).unwrap().len());
        assert_eq!(summary.skipped, [] as [String; 0]);
        assert!(summary.compression_ratio().is_some());
    }

    #[test]
    fn writes_a_real_zstd_frame() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        pack(staging.path(), &archive).unwrap();

        // zstd magic number, little-endian 0xFD2FB528.
        assert_eq!(&fs::read(&archive).unwrap()[..4], &[0x28, 0xB5, 0x2F, 0xFD]);
    }

    #[test]
    fn stores_the_manifest_first() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let entries = list_entries(&archive).unwrap();

        assert_eq!(entries[0], MANIFEST_FILE_NAME);
        assert_eq!(entries.len(), 5);
    }

    #[test]
    fn uses_forward_slashes_inside_the_archive() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let entries = list_entries(&archive).unwrap();

        assert!(
            entries.contains(&"files/Documents/notes.txt".to_string()),
            "unexpected entries: {entries:?}"
        );
        assert!(
            entries.iter().all(|name| !name.contains('\\')),
            "archive paths must be portable: {entries:?}"
        );
    }

    #[test]
    fn packs_in_a_reproducible_order() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();

        let first = out.path().join("a.lmg");
        let second = out.path().join("b.lmg");
        pack(staging.path(), &first).unwrap();
        pack(staging.path(), &second).unwrap();

        assert_eq!(
            list_entries(&first).unwrap(),
            list_entries(&second).unwrap()
        );
    }

    #[test]
    fn round_trips_contents_and_verifies_against_the_manifest() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let restored = tempfile::tempdir().unwrap();
        let written = unpack(&archive, restored.path()).unwrap();

        assert_eq!(written.len(), 5);
        assert_eq!(
            fs::read_to_string(manifest::resolve_under(
                restored.path(),
                "files/Documents/notes.txt"
            ))
            .unwrap(),
            "catatan penting"
        );

        // The end-to-end guarantee: hashes recorded at capture still hold after
        // a compress/decompress round trip.
        let manifest = Manifest::read_from(&restored.path().join(MANIFEST_FILE_NAME)).unwrap();
        let issues = manifest.verify_files(restored.path()).unwrap();

        assert_eq!(issues, [] as [manifest::VerificationIssue; 0]);
    }

    #[test]
    fn round_trips_a_file_larger_than_one_buffer() {
        let staging = staging();
        let payload: Vec<u8> = (0_usize..512 * 1024)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect();
        let source = manifest::resolve_under(staging.path(), "files/Documents/big.bin");
        fs::write(&source, &payload).unwrap();

        // Re-record the manifest so the new file is covered by a hash.
        let mut manifest = Manifest::read_from(&staging.path().join(MANIFEST_FILE_NAME)).unwrap();
        manifest
            .add_file("files/Documents/big.bin", &source)
            .unwrap();
        manifest
            .write_to(&staging.path().join(MANIFEST_FILE_NAME))
            .unwrap();

        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let restored = tempfile::tempdir().unwrap();
        unpack(&archive, restored.path()).unwrap();

        assert_eq!(
            fs::read(manifest::resolve_under(
                restored.path(),
                "files/Documents/big.bin"
            ))
            .unwrap(),
            payload
        );
        assert_eq!(
            Manifest::read_from(&restored.path().join(MANIFEST_FILE_NAME))
                .unwrap()
                .verify_files(restored.path())
                .unwrap(),
            [] as [manifest::VerificationIssue; 0]
        );
    }

    #[test]
    fn reads_the_manifest_without_extracting() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let manifest = read_manifest(&archive).unwrap();

        assert_eq!(manifest.source_os, "Windows 11");
        assert!(manifest.apps_included);
        assert!(manifest.wifi_included);
        assert_eq!(manifest.files.len(), 4);
    }

    #[test]
    fn inspects_archive_summary_without_extracting_files() {
        let staging = staging();
        fs::write(
            manifest::resolve_under(staging.path(), "apps/winget.json"),
            r#"{"Sources":[{"Packages":[{"PackageIdentifier":"Git.Git"}]}]}"#,
        )
        .unwrap();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let summary = inspect(&archive).unwrap();

        assert!(summary.archive_bytes > 0);
        assert_eq!(summary.manifest.source_os, "Windows 11");
        assert_eq!(summary.packages, vec!["Git.Git"]);
        assert_eq!(summary.wifi_profile_count, 1);
        assert_eq!(summary.wallpaper_entry, None);
        assert_eq!(summary.user_file_count, 2);
        assert_eq!(
            summary.folders,
            vec![
                FolderSummary {
                    name: "Desktop".to_string(),
                    file_count: 1,
                },
                FolderSummary {
                    name: "Documents".to_string(),
                    file_count: 1,
                },
            ]
        );
    }

    #[test]
    fn packs_entries_from_scattered_locations() {
        let staging = staging();
        let elsewhere = tempfile::tempdir().unwrap();
        let loose = elsewhere.path().join("laporan.txt");
        fs::write(&loose, "dari folder lain").unwrap();

        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        // Sources live in two unrelated directories but land side by side.
        let summary = pack_entries(
            vec![
                ArchiveEntry::new("files/Documents/laporan.txt", &loose),
                ArchiveEntry::new(MANIFEST_FILE_NAME, staging.path().join(MANIFEST_FILE_NAME)),
            ],
            &archive,
        )
        .unwrap();

        assert_eq!(summary.files, 2);

        let restored = tempfile::tempdir().unwrap();
        unpack(&archive, restored.path()).unwrap();

        assert_eq!(
            fs::read_to_string(manifest::resolve_under(
                restored.path(),
                "files/Documents/laporan.txt"
            ))
            .unwrap(),
            "dari folder lain"
        );
    }

    #[test]
    fn packed_entries_still_put_the_manifest_first() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");

        // Manifest supplied last; the packer must reorder it to the front.
        pack_entries(
            vec![
                ArchiveEntry::new(
                    "apps/winget.json",
                    manifest::resolve_under(staging.path(), "apps/winget.json"),
                ),
                ArchiveEntry::new(MANIFEST_FILE_NAME, staging.path().join(MANIFEST_FILE_NAME)),
            ],
            &archive,
        )
        .unwrap();

        assert_eq!(list_entries(&archive).unwrap()[0], MANIFEST_FILE_NAME);
    }

    #[test]
    fn refuses_to_pack_entries_without_a_manifest() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();

        let err = pack_entries(
            vec![ArchiveEntry::new(
                "apps/winget.json",
                manifest::resolve_under(staging.path(), "apps/winget.json"),
            )],
            &out.path().join("backup.lmg"),
        )
        .unwrap_err();

        assert!(matches!(err.root(), Error::MissingManifest { .. }));
        let error = chain(&err);
        assert!(
            error.contains("unrestorable archive"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn refuses_to_pack_a_directory_without_a_manifest() {
        let staging = tempfile::tempdir().unwrap();
        fs::write(staging.path().join("stray.txt"), "no manifest here").unwrap();
        let out = tempfile::tempdir().unwrap();

        let err = pack(staging.path(), &out.path().join("backup.lmg")).unwrap_err();

        assert!(matches!(err.root(), Error::MissingManifest { .. }));
        let error = chain(&err);
        assert!(
            error.contains("unrestorable archive"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn refuses_to_pack_something_that_is_not_a_directory() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_dir = dir.path().join("file.txt");
        fs::write(&not_a_dir, "x").unwrap();

        let err = pack(&not_a_dir, &dir.path().join("backup.lmg")).unwrap_err();

        assert!(matches!(err.root(), Error::NotADirectory { .. }));
        let error = chain(&err);
        assert!(error.contains("is not a directory"), "unexpected: {error}");
    }

    /// Builds a raw tar byte stream holding one regular-file entry at `name`.
    ///
    /// Hand-rolled on purpose: `tar::Builder` refuses to *write* a `..` path,
    /// which is precisely why it cannot produce the hostile archive needed to
    /// test that we refuse to *read* one.
    fn raw_tar(name: &str, payload: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];

        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0"); // mode
        header[108..116].copy_from_slice(b"0000000\0"); // uid
        header[116..124].copy_from_slice(b"0000000\0"); // gid
        header[124..136].copy_from_slice(format!("{:011o}\0", payload.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0"); // mtime
        header[148..156].copy_from_slice(b"        "); // checksum counts as spaces
        header[156] = b'0'; // regular file
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");

        let checksum: u32 = header.iter().map(|&byte| u32::from(byte)).sum();
        header[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());

        let mut tar = header.to_vec();
        tar.extend_from_slice(payload);
        tar.resize(tar.len().next_multiple_of(512), 0);
        tar.extend_from_slice(&[0u8; 1024]); // two zero blocks end an archive
        tar
    }

    fn hostile_archive(dir: &Path, name: &str) -> PathBuf {
        let archive = dir.join("evil.lmg");
        let tar = raw_tar(name, b"pwned");

        let mut encoder = zstd::Encoder::new(File::create(&archive).unwrap(), 0).unwrap();
        encoder.write_all(&tar).unwrap();
        encoder.finish().unwrap();

        archive
    }

    #[test]
    fn rejects_an_archive_entry_that_escapes_the_destination() {
        let dir = tempfile::tempdir().unwrap();
        let archive = hostile_archive(dir.path(), "../escaped.txt");

        let dest = dir.path().join("dest");
        let err = unpack(&archive, &dest).unwrap_err();

        assert!(matches!(err.root(), Error::UnsafeArchivePath { .. }));
        let error = chain(&err);
        assert!(
            error.contains("escapes the destination"),
            "unexpected error: {error}"
        );
        assert!(
            !dir.path().join("escaped.txt").exists(),
            "the traversal must not have written anything"
        );
    }

    #[test]
    fn rejects_a_deeply_nested_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let archive = hostile_archive(dir.path(), "files/../../escaped.txt");

        let error = chain(&unpack(&archive, &dir.path().join("dest")).unwrap_err());

        assert!(
            error.contains("escapes the destination"),
            "unexpected error: {error}"
        );
        assert!(!dir.path().join("escaped.txt").exists());
    }

    #[test]
    fn rejects_an_absolute_archive_entry() {
        let dir = tempfile::tempdir().unwrap();
        let archive = hostile_archive(dir.path(), "C:\\Windows\\System32\\evil.dll");

        let error = chain(&unpack(&archive, &dir.path().join("dest")).unwrap_err());

        assert!(
            error.contains("escapes the destination"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn the_hostile_archive_helper_produces_a_readable_tar() {
        // Guards the traversal tests above from passing for the wrong reason:
        // a malformed header would fail before our path check ran.
        let dir = tempfile::tempdir().unwrap();
        let archive = hostile_archive(dir.path(), "harmless.txt");

        assert_eq!(list_entries(&archive).unwrap(), vec!["harmless.txt"]);

        let dest = dir.path().join("dest");
        assert_eq!(unpack(&archive, &dest).unwrap(), vec!["harmless.txt"]);
        assert_eq!(
            fs::read_to_string(dest.join("harmless.txt")).unwrap(),
            "pwned"
        );
    }

    #[test]
    fn rejects_a_file_that_is_not_an_archive() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("backup.lmg");
        fs::write(&fake, "this is plain text, not zstd").unwrap();

        assert!(unpack(&fake, &dir.path().join("dest")).is_err());
        assert!(read_manifest(&fake).is_err());
    }

    #[test]
    fn rejects_a_truncated_archive() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        // Lop off the tail to simulate a half-finished copy to a USB stick.
        let bytes = fs::read(&archive).unwrap();
        let mut truncated = File::create(&archive).unwrap();
        truncated.write_all(&bytes[..bytes.len() / 2]).unwrap();
        truncated.sync_all().unwrap();
        drop(truncated);

        let restored = tempfile::tempdir().unwrap();

        assert!(unpack(&archive, restored.path()).is_err());
    }

    /// An archive holding one unrelated file and no manifest.
    fn archive_without_a_manifest(dir: &Path) -> PathBuf {
        let archive = dir.join("empty.lmg");

        let encoder = zstd::Encoder::new(File::create(&archive).unwrap(), 0).unwrap();
        let mut builder = tar::Builder::new(encoder);
        let payload = b"x";
        let mut header = tar::Header::new_gnu();
        header.set_size(payload.len() as u64);
        header.set_cksum();
        builder
            .append_data(&mut header, "stray.txt", &payload[..])
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();

        archive
    }

    #[test]
    fn reading_a_manifest_from_an_archive_without_one_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let archive = archive_without_a_manifest(dir.path());

        let err = read_manifest(&archive).unwrap_err();
        assert!(matches!(err.root(), Error::MissingManifest { .. }));
        let error = chain(&err);

        assert!(
            error.contains("contains no manifest.json"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn unpacking_creates_the_destination_directory() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("backup.lmg");
        pack(staging.path(), &archive).unwrap();

        let dest = out.path().join("nested").join("dest");
        unpack(&archive, &dest).unwrap();

        assert!(dest.join(MANIFEST_FILE_NAME).is_file());
    }

    #[test]
    fn packing_creates_the_archive_parent_directory() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("nested").join("deeper").join("backup.lmg");

        pack(staging.path(), &archive).unwrap();

        assert!(archive.is_file());
    }

    #[test]
    fn cancelling_mid_pack_removes_partial_archive_file() {
        let staging = staging();
        let out = tempfile::tempdir().unwrap();
        let archive = out.path().join("cancelled.lmg");

        let token = CancelToken::new();
        let err = pack_with_progress(
            staging.path(),
            &archive,
            &|event: &ProgressEvent| {
                if event.items_done == 1 {
                    token.cancel();
                }
            },
            &token,
        )
        .unwrap_err();

        assert!(err.is_cancelled());
        assert!(
            !archive.exists(),
            "partial .lmg file should have been cleaned up on cancellation"
        );
    }
}
