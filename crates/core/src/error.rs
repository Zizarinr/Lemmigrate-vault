//! Typed error hierarchy for `lemmigrate-core`.
//!
//! Following library error-handling best practices, `lemmigrate-core` exposes a
//! structured [`Error`] enum implementing [`std::error::Error`] rather than an
//! erased `anyhow::Error`. Binary frontends (such as `lemmigrate-cli`) can still
//! propagate [`Result<T>`] seamlessly into `anyhow::Result`, while graphical
//! frontends (such as the Tauri wizard) can inspect [`Error::root`] or convert
//! errors into serializable [`ErrorInfo`] payloads via [`Error::to_info`].

use std::fmt::{self, Write as _};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Convenience alias for fallible operations in `lemmigrate-core`.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Machine- and human-readable error payload suitable for IPC serialization
/// (e.g. Tauri command responses to a React frontend).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    /// Stable `snake_case` identifier for the root failure category
    /// (e.g. `"cancelled"`, `"verification_failed"`, `"unsupported_schema"`).
    pub code: &'static str,
    /// Top-level human-readable summary message.
    pub message: String,
    /// Full causal chain separated by `": "`, suitable for expandable error logs.
    pub detail: String,
}

/// Every failure mode produced by `lemmigrate-core`.
///
/// Higher-level operations attach human-readable stage or path descriptions via
/// [`Error::Context`]. Call [`Error::root`] to inspect the underlying semantic
/// variant regardless of how many context layers wrap it.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// Additional stage or path context wrapping an underlying [`Error`].
    Context {
        /// Human-readable description of the step that failed.
        context: String,
        /// The underlying cause.
        source: Box<Self>,
    },

    /// The operation was aborted cooperatively via [`crate::CancelToken`].
    Cancelled,

    /// An archive's `schema_version` cannot be read by this build.
    UnsupportedSchema {
        /// Version string declared in `manifest.json`.
        found: String,
        /// Version string supported by this build.
        expected: &'static str,
    },

    /// A `schema_version` string was not a valid `MAJOR.MINOR.PATCH` triple.
    InvalidSchemaVersion {
        /// Raw version string from `manifest.json`.
        version: String,
        /// Why parsing failed.
        reason: &'static str,
    },

    /// One or more extracted files did not match their recorded SHA-256 digests.
    VerificationFailed {
        /// Number of missing or tampered files detected.
        issue_count: usize,
    },

    /// An archive (or staging directory) lacks its required `manifest.json`.
    MissingManifest {
        /// Human-readable explanation of where `manifest.json` was expected.
        detail: String,
    },

    /// An archive or manifest entry attempted path traversal or used an unsafe path.
    UnsafeArchivePath {
        /// Description of the rejected path.
        detail: String,
    },

    /// A manifest entry carried a malformed SHA-256 hex digest.
    InvalidDigest {
        /// Normalised archive path of the entry.
        relative_path: String,
        /// Invalid digest value.
        digest: String,
    },

    /// Expected a directory on disk, but the path was missing or a file.
    NotADirectory {
        /// Path that failed the directory check.
        path: PathBuf,
    },

    /// Expected a file on disk, but it was missing.
    MissingFile {
        /// Context describing what the file represents (e.g. `"no app list to import at"`).
        message: String,
        /// Path that was checked.
        path: PathBuf,
    },

    /// An external tool reported exit status `0` without writing its expected output file.
    MissingCommandOutput {
        /// Command invocation label, e.g. `"winget export"`.
        command: &'static str,
        /// Expected output path that was absent.
        path: PathBuf,
    },

    /// An external command could not be spawned by the OS.
    CommandLaunch {
        /// Executable name.
        program: String,
        /// Underlying OS process-creation error.
        source: std::io::Error,
    },

    /// An external command ran and exited with a non-zero status or signal.
    CommandFailed {
        /// Executable name.
        program: String,
        /// Exit code, or `None` when terminated by a signal.
        status: Option<i32>,
        /// First non-empty diagnostic line from `stderr` or `stdout` (prefixed with `": "` when non-empty).
        detail: String,
    },

    /// Cryptographic 6-digit PIN pairing or AEAD frame authentication failed.
    PairingFailed {
        /// Human-readable description of why pairing or authentication was rejected.
        detail: String,
    },

    /// Direct LAN discovery or TCP transfer protocol failure.
    Network {
        /// Human-readable description of the network failure.
        detail: String,
    },

    /// Filesystem or stream I/O failure.
    Io(std::io::Error),

    /// JSON serialization or deserialization failure.
    Json(serde_json::Error),

    /// Directory traversal failure.
    WalkDir(walkdir::Error),
}

impl Error {
    /// Peels away any [`Error::Context`] layers to return the leaf semantic variant.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use lemmigrate_core::Error;
    ///
    /// let inner = Error::NotADirectory { path: PathBuf::from("Dokuments") };
    /// let wrapped = inner.with_context("capture preflight failed");
    ///
    /// assert!(matches!(wrapped.root(), Error::NotADirectory { .. }));
    /// ```
    #[must_use]
    pub fn root(&self) -> &Self {
        let mut current = self;
        while let Self::Context { source, .. } = current {
            current = source;
        }
        current
    }

    /// Returns `true` when the root cause of this error is [`Error::Cancelled`].
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        matches!(self.root(), Self::Cancelled)
    }

    /// Stable machine-readable identifier for [`Self::root`], suitable for UI
    /// branching and error localization.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self.root() {
            Self::Context { .. } => "internal_context",
            Self::Cancelled => "cancelled",
            Self::UnsupportedSchema { .. } => "unsupported_schema",
            Self::InvalidSchemaVersion { .. } => "invalid_schema_version",
            Self::VerificationFailed { .. } => "verification_failed",
            Self::MissingManifest { .. } => "missing_manifest",
            Self::UnsafeArchivePath { .. } => "unsafe_archive_path",
            Self::InvalidDigest { .. } => "invalid_digest",
            Self::NotADirectory { .. } => "not_a_directory",
            Self::MissingFile { .. } => "missing_file",
            Self::MissingCommandOutput { .. } => "missing_command_output",
            Self::CommandLaunch { .. } => "command_launch_failed",
            Self::CommandFailed { .. } => "command_failed",
            Self::PairingFailed { .. } => "pairing_failed",
            Self::Network { .. } => "network_error",
            Self::Io(_) => "io_error",
            Self::Json(_) => "json_error",
            Self::WalkDir(_) => "walkdir_error",
        }
    }

    /// Converts this error into a serializable [`ErrorInfo`] snapshot for IPC/GUI transport.
    ///
    /// # Examples
    ///
    /// ```
    /// use lemmigrate_core::Error;
    ///
    /// let info = Error::Cancelled.with_context("backup stopped").to_info();
    /// assert_eq!(info.code, "cancelled");
    /// assert_eq!(info.message, "backup stopped");
    /// assert_eq!(info.detail, "backup stopped: operation cancelled by user");
    /// ```
    #[must_use]
    pub fn to_info(&self) -> ErrorInfo {
        ErrorInfo {
            code: self.code(),
            message: self.to_string(),
            detail: self.display_chain(),
        }
    }

    /// Wraps this error with an additional human-readable context message.
    #[must_use]
    pub fn with_context(self, context: impl Into<String>) -> Self {
        Self::Context {
            context: context.into(),
            source: Box::new(self),
        }
    }

    /// Formats the entire causal chain separated by `": "`, matching `anyhow`'s `{:#}` format.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use lemmigrate_core::Error;
    ///
    /// let err = Error::NotADirectory { path: PathBuf::from("Missing") }
    ///     .with_context("failed to scan user folder");
    ///
    /// assert_eq!(
    ///     err.display_chain(),
    ///     "failed to scan user folder: `Missing` is not a directory"
    /// );
    /// ```
    #[must_use]
    pub fn display_chain(&self) -> String {
        let mut out = self.to_string();
        let mut current: &dyn std::error::Error = self;
        while let Some(source) = current.source() {
            let _ = write!(out, ": {source}");
            current = source;
        }
        out
    }

    /// Returns the message of the innermost [`std::error::Error`] cause.
    #[must_use]
    pub fn root_cause_message(&self) -> String {
        let mut current: &dyn std::error::Error = self;
        while let Some(source) = current.source() {
            current = source;
        }
        current.to_string()
    }
}

impl From<Error> for ErrorInfo {
    fn from(error: Error) -> Self {
        error.to_info()
    }
}

impl From<&Error> for ErrorInfo {
    fn from(error: &Error) -> Self {
        error.to_info()
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Context { context, .. } => f.write_str(context),
            Self::Cancelled => f.write_str("operation cancelled by user"),
            Self::UnsupportedSchema { found, expected } => write!(
                f,
                "archive schema {found} is not supported by this build (expected {expected})"
            ),
            Self::InvalidSchemaVersion { version, reason } => {
                write!(f, "unreadable schema_version `{version}`: {reason}")
            }
            Self::VerificationFailed { issue_count } => write!(
                f,
                "refusing to restore: {issue_count} file(s) in the archive failed checksum verification"
            ),
            Self::MissingManifest { detail }
            | Self::UnsafeArchivePath { detail }
            | Self::PairingFailed { detail }
            | Self::Network { detail } => f.write_str(detail),
            Self::InvalidDigest {
                relative_path,
                digest,
            } => write!(
                f,
                "`{relative_path}` has an invalid SHA-256 digest: `{digest}`"
            ),
            Self::NotADirectory { path } => write!(f, "`{}` is not a directory", path.display()),
            Self::MissingFile { message, path } => write!(f, "{message} `{}`", path.display()),
            Self::MissingCommandOutput { command, path } => write!(
                f,
                "`{command}` reported success but did not write `{}`",
                path.display()
            ),
            Self::CommandLaunch { program, .. } => write!(
                f,
                "failed to launch `{program}` — is it installed and on PATH?"
            ),
            Self::CommandFailed {
                program,
                status: Some(code),
                detail,
            } => write!(f, "`{program}` exited with status {code}{detail}"),
            Self::CommandFailed {
                program,
                status: None,
                detail,
            } => write!(f, "`{program}` was terminated by a signal{detail}"),
            Self::Io(err) => fmt::Display::fmt(err, f),
            Self::Json(err) => fmt::Display::fmt(err, f),
            Self::WalkDir(err) => fmt::Display::fmt(err, f),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Context { source, .. } => Some(source.as_ref()),
            Self::CommandLaunch { source, .. } | Self::Io(source) => Some(source),
            Self::Json(source) => Some(source),
            Self::WalkDir(source) => Some(source),
            Self::Cancelled
            | Self::UnsupportedSchema { .. }
            | Self::InvalidSchemaVersion { .. }
            | Self::VerificationFailed { .. }
            | Self::MissingManifest { .. }
            | Self::UnsafeArchivePath { .. }
            | Self::InvalidDigest { .. }
            | Self::NotADirectory { .. }
            | Self::MissingFile { .. }
            | Self::MissingCommandOutput { .. }
            | Self::CommandFailed { .. }
            | Self::PairingFailed { .. }
            | Self::Network { .. } => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<walkdir::Error> for Error {
    fn from(error: walkdir::Error) -> Self {
        Self::WalkDir(error)
    }
}

/// Internal ergonomic helpers for attaching stage or path context to [`Result`].
pub(crate) trait ResultExt<T> {
    /// Wraps an `Err` with a static or pre-allocated context message.
    fn context(self, context: impl Into<String>) -> Result<T>;

    /// Wraps an `Err` lazily, avoiding formatting allocations on the `Ok` path.
    fn with_context<C, F>(self, f: F) -> Result<T>
    where
        C: Into<String>,
        F: FnOnce() -> C;
}

impl<T, E> ResultExt<T> for std::result::Result<T, E>
where
    E: Into<Error>,
{
    fn context(self, context: impl Into<String>) -> Result<T> {
        self.map_err(|err| err.into().with_context(context))
    }

    fn with_context<C, F>(self, f: F) -> Result<T>
    where
        C: Into<String>,
        F: FnOnce() -> C,
    {
        self.map_err(|err| err.into().with_context(f()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_size_stays_compact_on_the_stack() {
        assert!(
            std::mem::size_of::<Error>() <= 80,
            "Error grew to {} bytes",
            std::mem::size_of::<Error>()
        );
    }

    #[test]
    fn root_peels_nested_context_layers() {
        let base = Error::UnsupportedSchema {
            found: "0.2.0".to_string(),
            expected: "0.1.0",
        };
        let nested = base
            .with_context("invalid manifest")
            .with_context("restore failed");

        assert!(matches!(
            nested.root(),
            Error::UnsupportedSchema { found, expected: "0.1.0" } if found == "0.2.0"
        ));
        assert_eq!(nested.code(), "unsupported_schema");
        assert_eq!(
            nested.display_chain(),
            "restore failed: invalid manifest: archive schema 0.2.0 is not supported by this build (expected 0.1.0)"
        );
    }

    #[test]
    fn cancelled_error_is_detected_through_context_and_serializes_to_info() {
        let err = Error::Cancelled.with_context("while packing archive");
        assert!(err.is_cancelled());

        let info = ErrorInfo::from(&err);
        assert_eq!(info.code, "cancelled");
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("\"code\":\"cancelled\""));
    }

    #[test]
    fn root_cause_reaches_inner_io_error() {
        let io_err = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Access is denied.");
        let err: Result<()> = Err::<(), _>(io_err)
            .context("failed to open file")
            .context("failed to hash file");

        assert_eq!(err.unwrap_err().root_cause_message(), "Access is denied.");
    }
}
