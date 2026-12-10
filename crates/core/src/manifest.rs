//! The `manifest.json` that sits at the root of every `.lmg` archive.
//!
//! The manifest is the contract between capture and restore: it records what was
//! captured, on which OS, and the SHA-256 of every packed file so restore can
//! refuse to touch a corrupted archive. See SPEC.md §5 for the on-disk schema.

use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, ResultExt as _};
use crate::hasher;
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
use crate::timestamp;

/// Schema version written by this build (SPEC.md §5).
pub const SCHEMA_VERSION: &str = "0.1.0";

/// Parsed `(major, minor)` of [`SCHEMA_VERSION`], avoiding fallible runtime
/// parsing of our own compile-time constant.
const OWN_SCHEMA_MAJOR_MINOR: (u64, u64) = (0, 1);

/// Canonical file name of the manifest inside an archive.
pub const MANIFEST_FILE_NAME: &str = "manifest.json";

/// One captured file and the digest it must still have after extraction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Path inside the archive, always `/`-separated (e.g. `files/Documents/notes.txt`).
    pub relative_path: String,
    /// Lowercase hex SHA-256 of the file contents.
    pub sha256: String,
}

/// Contents of `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Semver schema version string (e.g. `"0.1.0"`).
    pub schema_version: String,
    /// RFC 3339 UTC timestamp of the capture.
    pub created_at: String,
    /// Human-readable OS of the source machine, e.g. `Windows 11 (build 26200)`.
    pub source_os: String,
    /// Whether `apps/winget.json` is present in the archive.
    pub apps_included: bool,
    /// Whether `settings/wifi/*.xml` profiles are present in the archive.
    pub wifi_included: bool,
    /// Every regular file stored in the archive alongside its SHA-256 digest.
    #[serde(default)]
    pub files: Vec<FileEntry>,
}

impl Manifest {
    /// Starts a manifest for a capture happening right now.
    ///
    /// # Examples
    ///
    /// ```
    /// use lemmigrate_core::{Manifest, SCHEMA_VERSION};
    ///
    /// let manifest = Manifest::new("Windows 11").with_apps(true);
    /// assert_eq!(manifest.schema_version, SCHEMA_VERSION);
    /// assert!(manifest.apps_included);
    /// ```
    #[must_use]
    pub fn new(source_os: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION.to_string(),
            created_at: timestamp::now_rfc3339(),
            source_os: source_os.into(),
            apps_included: false,
            wifi_included: false,
            files: Vec::new(),
        }
    }

    /// Marks whether `apps/winget.json` is present.
    #[must_use]
    pub fn with_apps(mut self, included: bool) -> Self {
        self.apps_included = included;
        self
    }

    /// Marks whether `settings/wifi/` is present.
    #[must_use]
    pub fn with_wifi(mut self, included: bool) -> Self {
        self.wifi_included = included;
        self
    }

    /// Records an already-hashed entry.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsafeArchivePath`] if `relative_path` escapes the
    /// archive root, or [`Error::InvalidDigest`] if `sha256` is not a 64-char
    /// hex string.
    pub fn push_entry(
        &mut self,
        relative_path: impl AsRef<Path>,
        sha256: impl Into<String>,
    ) -> Result<()> {
        let relative_path = normalize_archive_path(relative_path.as_ref())?;
        let sha256 = sha256.into();

        if !hasher::is_valid_digest(&sha256) {
            return Err(Error::InvalidDigest {
                relative_path,
                digest: sha256,
            });
        }

        self.files.push(FileEntry {
            relative_path,
            sha256: sha256.to_ascii_lowercase(),
        });
        Ok(())
    }

    /// Hashes `source` on disk and records it under `relative_path`.
    ///
    /// # Errors
    ///
    /// Returns an error if `source` cannot be hashed or `relative_path` is not a
    /// safe relative archive path.
    pub fn add_file(&mut self, relative_path: impl AsRef<Path>, source: &Path) -> Result<()> {
        let digest = hasher::hash_file(source)?;
        self.push_entry(relative_path, digest)
    }

    /// Looks up an entry by its archive path.
    #[must_use]
    pub fn entry(&self, relative_path: &str) -> Option<&FileEntry> {
        self.files
            .iter()
            .find(|entry| entry.relative_path == relative_path)
    }

    /// Returns `true` when the manifest lists a desktop wallpaper under `settings/`.
    #[must_use]
    pub fn has_wallpaper(&self) -> bool {
        self.files.iter().any(|entry| {
            matches!(
                entry.relative_path.as_str(),
                "settings/wallpaper.jpg" | "settings/wallpaper.png" | "settings/wallpaper.bmp"
            )
        })
    }

    /// Rejects manifests this build cannot read.
    ///
    /// While the schema is pre-1.0, every minor bump is treated as breaking.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidSchemaVersion`] if `schema_version` is malformed,
    /// or [`Error::UnsupportedSchema`] if it is incompatible with [`SCHEMA_VERSION`].
    pub fn ensure_supported(&self) -> Result<()> {
        let (major, minor, _) = parse_version(&self.schema_version)?;
        let (own_major, own_minor) = OWN_SCHEMA_MAJOR_MINOR;

        let compatible = major == own_major && (major > 0 || minor == own_minor);
        if !compatible {
            return Err(Error::UnsupportedSchema {
                found: self.schema_version.clone(),
                expected: SCHEMA_VERSION,
            });
        }
        Ok(())
    }

    /// Re-hashes every listed file under `root` and reports what does not line up.
    ///
    /// An empty result means the archive is intact. Called by `restore` before
    /// anything is written to the target machine.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if an existing file under `root` cannot be read for
    /// hashing.
    pub fn verify_files(&self, root: &Path) -> Result<Vec<VerificationIssue>> {
        self.verify_files_with_progress(root, &NoopProgress, &CancelToken::new())
    }

    /// Re-hashes every listed file under `root`, streaming [`ProgressPhase::VerifyingChecksums`]
    /// events and respecting cooperative `cancel`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Cancelled`] if `cancel` is triggered, or an I/O error if
    /// an existing file under `root` cannot be read for hashing.
    pub fn verify_files_with_progress(
        &self,
        root: &Path,
        sink: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<Vec<VerificationIssue>> {
        let total = self.files.len();
        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::VerifyingChecksums).with_totals(total, 0),
        );

        let mut issues = Vec::new();
        let mut bytes_verified = 0u64;

        for (index, entry) in self.files.iter().enumerate() {
            cancel.check()?;
            let path = resolve_under(root, &entry.relative_path);

            if !path.is_file() {
                issues.push(VerificationIssue {
                    relative_path: entry.relative_path.clone(),
                    kind: IssueKind::Missing,
                });
                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::VerifyingChecksums)
                        .with_totals(total, 0)
                        .with_done(index + 1, bytes_verified)
                        .with_item(&entry.relative_path),
                );
                continue;
            }

            bytes_verified += fs::metadata(&path).map_or(0, |meta| meta.len());
            let actual = hasher::hash_file_with_cancel(&path, cancel)?;
            if !actual.eq_ignore_ascii_case(&entry.sha256) {
                issues.push(VerificationIssue {
                    relative_path: entry.relative_path.clone(),
                    kind: IssueKind::DigestMismatch {
                        expected: entry.sha256.clone(),
                        actual,
                    },
                });
            }

            sink.on_progress(
                &ProgressEvent::phase(ProgressPhase::VerifyingChecksums)
                    .with_totals(total, 0)
                    .with_done(index + 1, bytes_verified)
                    .with_item(&entry.relative_path),
            );
        }

        Ok(issues)
    }

    /// Serializes to the pretty JSON that is written into the archive.
    ///
    /// # Errors
    ///
    /// Returns an error if serialization fails.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).context("failed to serialize manifest")
    }

    /// Parses a manifest and checks that this build supports its schema.
    ///
    /// # Errors
    ///
    /// Returns an error if `json` is malformed or declares an unsupported
    /// `schema_version`.
    pub fn from_json(json: &str) -> Result<Self> {
        let manifest: Self = serde_json::from_str(json).context("failed to parse manifest JSON")?;
        manifest.ensure_supported()?;
        Ok(manifest)
    }

    /// Writes the manifest to disk, creating parent directories as needed.
    ///
    /// # Errors
    ///
    /// Returns an error if parent directories or the file cannot be written.
    pub fn write_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create `{}`", parent.display()))?;
        }

        fs::write(path, self.to_json()?)
            .with_context(|| format!("failed to write manifest to `{}`", path.display()))
    }

    /// Reads and validates a manifest from disk.
    ///
    /// # Errors
    ///
    /// Returns an error if `path` cannot be read, contains invalid JSON, or
    /// uses an incompatible schema version.
    pub fn read_from(path: &Path) -> Result<Self> {
        let json = fs::read_to_string(path)
            .with_context(|| format!("failed to read manifest from `{}`", path.display()))?;

        Self::from_json(&json).with_context(|| format!("invalid manifest at `{}`", path.display()))
    }
}

/// Why a file failed verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IssueKind {
    /// Listed in the manifest but absent from the extracted archive.
    Missing,
    /// Present on disk, but its SHA-256 differed from the manifest.
    DigestMismatch {
        /// Expected lowercase hex digest from `manifest.json`.
        expected: String,
        /// Actual digest computed from the extracted file.
        actual: String,
    },
}

/// A single verification failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationIssue {
    /// Archive-relative path of the affected file.
    pub relative_path: String,
    /// Specific failure reason.
    pub kind: IssueKind,
}

impl fmt::Display for VerificationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            IssueKind::Missing => write!(f, "{}: missing from archive", self.relative_path),
            IssueKind::DigestMismatch { expected, actual } => write!(
                f,
                "{}: checksum mismatch (expected {expected}, got {actual})",
                self.relative_path
            ),
        }
    }
}

/// Converts a host path into a `/`-separated archive path.
///
/// Rejects absolute paths, drive prefixes and `..` so a hostile manifest cannot
/// make restore write outside the target directory.
///
/// # Errors
///
/// Returns [`Error::UnsafeArchivePath`] if `path` is empty, non-UTF-8, absolute,
/// prefixed with a drive letter, or contains `..`.
pub fn normalize_archive_path(path: &Path) -> Result<String> {
    let mut parts = Vec::new();

    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let part = part.to_str().ok_or_else(|| Error::UnsafeArchivePath {
                    detail: format!("`{}` is not valid UTF-8", path.display()),
                })?;
                parts.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(Error::UnsafeArchivePath {
                    detail: format!("`{}` is not a safe relative archive path", path.display()),
                });
            }
        }
    }

    if parts.is_empty() {
        return Err(Error::UnsafeArchivePath {
            detail: "archive path is empty".to_string(),
        });
    }

    Ok(parts.join("/"))
}

/// Resolves a `/`-separated archive path beneath `root` as a native OS path.
///
/// Joining the slash-separated string whole works on Windows, but yields mixed
/// separators (`C:\dest\Documents/notes.txt`) in user-facing messages. Joining
/// segment by segment keeps paths native.
#[must_use]
pub fn resolve_under(root: &Path, archive_path: &str) -> PathBuf {
    archive_path
        .split('/')
        .filter(|segment| !segment.is_empty())
        .fold(root.to_path_buf(), |path, segment| path.join(segment))
}

fn parse_version(version: &str) -> Result<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let parse_part = |part: Option<&str>, reason: &'static str| -> Result<u64> {
        let raw = part.ok_or_else(|| Error::InvalidSchemaVersion {
            version: version.to_string(),
            reason,
        })?;
        raw.parse::<u64>().map_err(|_| Error::InvalidSchemaVersion {
            version: version.to_string(),
            reason: "version components must be numbers",
        })
    };

    let major = parse_part(parts.next(), "expected exactly three dot-separated numbers")?;
    let minor = parse_part(parts.next(), "expected exactly three dot-separated numbers")?;
    let patch = parse_part(parts.next(), "expected exactly three dot-separated numbers")?;

    if parts.next().is_some() {
        return Err(Error::InvalidSchemaVersion {
            version: version.to_string(),
            reason: "expected exactly three dot-separated numbers",
        });
    }

    Ok((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIGEST_A: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const DIGEST_B: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn sample() -> Manifest {
        let mut manifest = Manifest::new("Windows 11").with_apps(true).with_wifi(true);
        manifest.created_at = "2026-12-08T10:00:00Z".to_string();
        manifest
            .push_entry("files/Documents/notes.txt", DIGEST_A)
            .unwrap();
        manifest
    }

    #[test]
    fn own_schema_constant_matches_parsed_schema_version() {
        let (major, minor, _) = parse_version(SCHEMA_VERSION).unwrap();
        assert_eq!((major, minor), OWN_SCHEMA_MAJOR_MINOR);
    }

    #[test]
    fn new_manifest_starts_empty_with_current_schema() {
        let manifest = Manifest::new("Windows 11");

        assert_eq!(manifest.schema_version, SCHEMA_VERSION);
        assert_eq!(manifest.source_os, "Windows 11");
        assert!(!manifest.apps_included);
        assert!(!manifest.wifi_included);
        assert_eq!(manifest.files, [] as [FileEntry; 0]);
        assert!(manifest.created_at.ends_with('Z'));
    }

    #[test]
    fn serializes_to_the_documented_schema() {
        let json = sample().to_json().unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(value["schema_version"], "0.1.0");
        assert_eq!(value["created_at"], "2026-12-08T10:00:00Z");
        assert_eq!(value["source_os"], "Windows 11");
        assert_eq!(value["apps_included"], true);
        assert_eq!(value["wifi_included"], true);
        assert_eq!(
            value["files"][0]["relative_path"],
            "files/Documents/notes.txt"
        );
        assert_eq!(value["files"][0]["sha256"], DIGEST_A);
    }

    #[test]
    fn survives_a_json_round_trip() {
        let manifest = sample();

        assert_eq!(
            Manifest::from_json(&manifest.to_json().unwrap()).unwrap(),
            manifest
        );
    }

    #[test]
    fn missing_files_field_defaults_to_empty() {
        let json = r#"{
            "schema_version": "0.1.0",
            "created_at": "2026-12-08T10:00:00Z",
            "source_os": "Windows 11",
            "apps_included": false,
            "wifi_included": false
        }"#;

        assert_eq!(
            Manifest::from_json(json).unwrap().files,
            [] as [FileEntry; 0]
        );
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(Manifest::from_json("{ not json").is_err());
    }

    #[test]
    fn rejects_an_incompatible_schema_version() {
        let mut manifest = sample();

        manifest.schema_version = "0.2.0".to_string();
        assert!(matches!(
            manifest.ensure_supported().unwrap_err(),
            Error::UnsupportedSchema { .. }
        ));

        manifest.schema_version = "1.0.0".to_string();
        assert!(matches!(
            manifest.ensure_supported().unwrap_err(),
            Error::UnsupportedSchema { .. }
        ));

        manifest.schema_version = "oops".to_string();
        assert!(matches!(
            manifest.ensure_supported().unwrap_err(),
            Error::InvalidSchemaVersion { .. }
        ));
    }

    #[test]
    fn accepts_a_patch_level_schema_bump() {
        let mut manifest = sample();
        manifest.schema_version = "0.1.7".to_string();

        assert!(manifest.ensure_supported().is_ok());
    }

    #[test]
    fn push_entry_normalizes_paths_and_lowercases_digests() {
        let mut manifest = Manifest::new("Windows 11");
        manifest
            .push_entry(
                Path::new("files\\Desktop\\.\\todo.md"),
                DIGEST_A.to_uppercase(),
            )
            .unwrap();

        let entry = &manifest.files[0];
        assert_eq!(entry.relative_path, "files/Desktop/todo.md");
        assert_eq!(entry.sha256, DIGEST_A);
    }

    #[test]
    fn push_entry_rejects_bad_digests_and_unsafe_paths() {
        let mut manifest = Manifest::new("Windows 11");

        assert!(matches!(
            manifest.push_entry("files/notes.txt", "deadbeef"),
            Err(Error::InvalidDigest { .. })
        ));
        assert!(
            manifest
                .push_entry("files/../../etc/passwd", DIGEST_A)
                .is_err()
        );
        assert!(
            manifest
                .push_entry("C:\\Windows\\system32", DIGEST_A)
                .is_err()
        );
        assert!(manifest.push_entry("", DIGEST_A).is_err());
        assert_eq!(manifest.files, [] as [FileEntry; 0]);
    }

    #[test]
    fn normalizes_only_safe_relative_paths() {
        assert_eq!(
            normalize_archive_path(Path::new("files/Documents/notes.txt")).unwrap(),
            "files/Documents/notes.txt"
        );
        assert_eq!(
            normalize_archive_path(Path::new("./settings/wallpaper.jpg")).unwrap(),
            "settings/wallpaper.jpg"
        );

        assert!(normalize_archive_path(Path::new("..")).is_err());
        assert!(normalize_archive_path(Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn looks_up_entries_by_archive_path() {
        let manifest = sample();

        assert_eq!(
            manifest.entry("files/Documents/notes.txt").unwrap().sha256,
            DIGEST_A
        );
        assert!(manifest.entry("files/Documents/absent.txt").is_none());
    }

    #[test]
    fn detects_wallpaper_entry_in_manifest() {
        let mut manifest = sample();
        assert!(!manifest.has_wallpaper());

        manifest
            .push_entry("settings/wallpaper.png", DIGEST_A)
            .unwrap();
        assert!(manifest.has_wallpaper());
    }

    #[test]
    fn add_file_hashes_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("notes.txt");
        std::fs::write(&source, b"abc").unwrap();

        let mut manifest = Manifest::new("Windows 11");
        manifest
            .add_file("files/Documents/notes.txt", &source)
            .unwrap();

        assert_eq!(manifest.files[0].sha256, DIGEST_A);
    }

    #[test]
    fn verify_files_passes_on_an_intact_archive() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("files/Documents/notes.txt");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"abc").unwrap();

        assert_eq!(
            sample().verify_files(dir.path()).unwrap(),
            [] as [VerificationIssue; 0]
        );
    }

    #[test]
    fn verify_files_reports_missing_files() {
        let dir = tempfile::tempdir().unwrap();

        let issues = sample().verify_files(dir.path()).unwrap();

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, IssueKind::Missing);
        assert_eq!(issues[0].relative_path, "files/Documents/notes.txt");
    }

    #[test]
    fn verify_files_reports_tampered_files() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("files/Documents/notes.txt");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"").unwrap();

        let issues = sample().verify_files(dir.path()).unwrap();

        assert_eq!(issues.len(), 1);
        assert_eq!(
            issues[0].kind,
            IssueKind::DigestMismatch {
                expected: DIGEST_A.to_string(),
                actual: DIGEST_B.to_string(),
            }
        );
        assert!(issues[0].to_string().contains("checksum mismatch"));
    }

    #[test]
    fn writes_and_reads_a_manifest_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("staging").join(MANIFEST_FILE_NAME);

        let manifest = sample();
        manifest.write_to(&path).unwrap();

        assert_eq!(Manifest::read_from(&path).unwrap(), manifest);
    }

    #[test]
    fn reading_a_missing_manifest_reports_the_path() {
        let dir = tempfile::tempdir().unwrap();

        let error = Manifest::read_from(&dir.path().join(MANIFEST_FILE_NAME))
            .unwrap_err()
            .display_chain();

        assert!(
            error.contains(MANIFEST_FILE_NAME),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn resolves_archive_paths_as_native_paths() {
        let root = Path::new("C:\\dest");

        // The result must contain no stray forward slashes on Windows.
        assert_eq!(
            resolve_under(root, "files/Documents/notes.txt"),
            root.join("files").join("Documents").join("notes.txt")
        );
        assert_eq!(
            resolve_under(root, "manifest.json"),
            root.join("manifest.json")
        );
        assert_eq!(resolve_under(root, ""), root);
    }

    #[test]
    fn parses_semver_triples() {
        assert_eq!(parse_version("0.1.0").unwrap(), (0, 1, 0));
        assert_eq!(parse_version("12.34.56").unwrap(), (12, 34, 56));

        assert!(parse_version("0.1").is_err());
        assert!(parse_version("0.1.0.1").is_err());
        assert!(parse_version("0.1.x").is_err());
    }
}
