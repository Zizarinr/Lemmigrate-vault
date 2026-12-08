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

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use walkdir::WalkDir;

use crate::manifest::{self, MANIFEST_FILE_NAME, Manifest};

/// Extension of a LemmeGrate archive.
pub const ARCHIVE_EXTENSION: &str = "lmg";

/// zstd level 3 — its default. Noticeably faster than the higher levels at a
/// compression ratio that is within a few percent of them for mixed user data.
const COMPRESSION_LEVEL: i32 = 3;

/// A `.lmg` opened for streaming reads: tar on top of zstd on top of a file.
/// `zstd::Decoder` supplies its own `BufReader`.
type ArchiveReader = tar::Archive<zstd::Decoder<'static, BufReader<File>>>;

/// What [`pack`] put into an archive.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    pub fn compression_ratio(&self) -> Option<f64> {
        (self.uncompressed_bytes > 0)
            .then(|| self.archive_bytes as f64 / self.uncompressed_bytes as f64)
    }
}

/// A file bound for the archive: where it lives now, and its path inside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveEntry {
    /// `/`-separated path inside the archive.
    pub archive_path: String,
    /// Where to read the bytes from.
    pub source: PathBuf,
}

impl ArchiveEntry {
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
pub fn pack(staging_dir: &Path, archive_path: &Path) -> Result<PackSummary> {
    run_pack(staging_dir, archive_path)
        .with_context(|| format!("failed to write archive `{}`", archive_path.display()))
}

fn run_pack(staging_dir: &Path, archive_path: &Path) -> Result<PackSummary> {
    if !staging_dir.is_dir() {
        bail!("`{}` is not a directory", staging_dir.display());
    }
    if !staging_dir.join(MANIFEST_FILE_NAME).is_file() {
        bail!(
            "`{}` has no {MANIFEST_FILE_NAME}; refusing to build an unrestorable archive",
            staging_dir.display()
        );
    }

    let contents = collect_entries(staging_dir)?;

    write_archive(contents.files, contents.skipped, archive_path)
}

/// Compresses an explicit list of files into `archive_path`.
///
/// Unlike [`pack`], the files stay where they are. Capture uses this to stream
/// the user's folders straight from their original locations: copying 100 GB of
/// `Documents` into a staging directory first would double the free space a
/// migration needs.
pub fn pack_entries(entries: Vec<ArchiveEntry>, archive_path: &Path) -> Result<PackSummary> {
    write_archive(entries, Vec::new(), archive_path)
        .with_context(|| format!("failed to write archive `{}`", archive_path.display()))
}

fn write_archive(
    mut entries: Vec<ArchiveEntry>,
    skipped: Vec<String>,
    archive_path: &Path,
) -> Result<PackSummary> {
    if !entries
        .iter()
        .any(|entry| entry.archive_path == MANIFEST_FILE_NAME)
    {
        bail!("refusing to build an unrestorable archive with no {MANIFEST_FILE_NAME}");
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

    let file = File::create(archive_path)
        .with_context(|| format!("failed to create `{}`", archive_path.display()))?;
    let encoder = zstd::Encoder::new(BufWriter::new(file), COMPRESSION_LEVEL)
        .context("failed to start zstd compression")?;
    let mut builder = tar::Builder::new(encoder);

    let mut summary = PackSummary {
        skipped,
        ..PackSummary::default()
    };

    for entry in &entries {
        builder
            .append_path_with_name(&entry.source, &entry.archive_path)
            .with_context(|| {
                format!("failed to add `{}` to the archive", entry.source.display())
            })?;

        summary.files += 1;
        summary.uncompressed_bytes += fs::metadata(&entry.source)
            .map(|meta| meta.len())
            .unwrap_or(0);
    }

    // Finish the tar trailer, then the zstd frame, then the file buffer. Each
    // layer must be closed explicitly or the archive is silently truncated.
    let encoder = builder.into_inner().context("failed to finalize the tar")?;
    let writer = encoder.finish().context("failed to finalize compression")?;
    writer
        .into_inner()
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

fn collect_entries(staging_dir: &Path) -> Result<StagingContents> {
    let mut files = Vec::new();
    let mut skipped = Vec::new();

    for entry in WalkDir::new(staging_dir).min_depth(1).sort_by_file_name() {
        let entry = entry.with_context(|| format!("failed to walk `{}`", staging_dir.display()))?;

        if entry.file_type().is_dir() {
            // Directories are implied by the files inside them.
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(staging_dir)
            .context("walked outside the staging directory")?;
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
pub fn unpack(archive_path: &Path, dest_dir: &Path) -> Result<Vec<String>> {
    run_unpack(archive_path, dest_dir)
        .with_context(|| format!("failed to extract archive `{}`", archive_path.display()))
}

fn run_unpack(archive_path: &Path, dest_dir: &Path) -> Result<Vec<String>> {
    fs::create_dir_all(dest_dir)
        .with_context(|| format!("failed to create `{}`", dest_dir.display()))?;

    let mut archive = open_archive(archive_path)?;
    let mut written = Vec::new();

    for entry in archive
        .entries()
        .context("failed to read archive entries")?
    {
        let mut entry = entry.context("failed to read an archive entry")?;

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

        written.push(archive_name);
    }

    Ok(written)
}

/// Reads `manifest.json` out of an archive without extracting the rest.
///
/// Cheap by design: [`pack`] stores the manifest first, so this stops reading
/// as soon as it has it. This is what `restore --dry-run` is built on.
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

    bail!("the archive contains no {MANIFEST_FILE_NAME}");
}

/// Lists the archive paths an archive holds, without extracting anything.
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

    /// Renders the whole `anyhow` context chain, the way the CLI reports it.
    fn chain(error: anyhow::Error) -> String {
        format!("{error:#}")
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
        assert!(summary.skipped.is_empty());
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

        assert!(issues.is_empty(), "verification failed: {issues:?}");
    }

    #[test]
    fn round_trips_a_file_larger_than_one_buffer() {
        let staging = staging();
        let payload: Vec<u8> = (0..512 * 1024).map(|i| (i % 251) as u8).collect();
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
        assert!(
            Manifest::read_from(&restored.path().join(MANIFEST_FILE_NAME))
                .unwrap()
                .verify_files(restored.path())
                .unwrap()
                .is_empty()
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

        let error = chain(
            pack_entries(
                vec![ArchiveEntry::new(
                    "apps/winget.json",
                    manifest::resolve_under(staging.path(), "apps/winget.json"),
                )],
                &out.path().join("backup.lmg"),
            )
            .unwrap_err(),
        );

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

        let error = chain(pack(staging.path(), &out.path().join("backup.lmg")).unwrap_err());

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

        let error = chain(pack(&not_a_dir, &dir.path().join("backup.lmg")).unwrap_err());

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
        let error = chain(unpack(&archive, &dest).unwrap_err());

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

        let error = chain(unpack(&archive, &dir.path().join("dest")).unwrap_err());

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

        let error = chain(unpack(&archive, &dir.path().join("dest")).unwrap_err());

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

        let error = chain(read_manifest(&archive).unwrap_err());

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
}
