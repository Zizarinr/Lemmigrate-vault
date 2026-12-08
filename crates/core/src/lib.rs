//! Core engine for Lemmigrate — the declarative Windows migration tool.
//!
//! All migration logic lives in this crate so that both `lemmigrate-cli` and
//! future graphical frontends drive the exact same capture, verification, and
//! restore code paths.
//!
//! ## Core Invariants
//!
//! - **External tools are never invoked directly.** Everything goes through
//!   [`process::CommandRunner`], keeping command construction and output
//!   parsing unit-testable without mutating a live Windows host.
//! - **User files are never staged during capture.** They are hashed in place
//!   by [`scanner`] and streamed directly into the `.lmg` archive by
//!   [`packager::pack_entries`], avoiding a 2× free-disk-space requirement.
//!
//! # Examples
//!
//! Selecting which optional categories to include alongside user folders:
//!
//! ```
//! use lemmigrate_core::Selection;
//!
//! let selection = Selection {
//!     wifi: false,
//!     ..Selection::all()
//! };
//! assert!(selection.apps);
//! assert!(!selection.wifi);
//! assert!(selection.wallpaper);
//! ```

pub mod capture;
pub mod elevation;
pub mod error;
pub mod hasher;
pub mod manifest;
pub mod packager;
pub mod process;
pub mod restore;
pub mod scanner;
pub mod timestamp;
pub mod wallpaper;
pub mod wifi;
pub mod winget;

pub use capture::{CaptureOptions, CaptureReport, Selection, StepStatus};
pub use error::{Error, Result};
pub use manifest::{FileEntry, Manifest, SCHEMA_VERSION, VerificationIssue};
pub use packager::{
    ArchiveSummary, FolderSummary, PackSummary, inspect, pack, read_manifest, unpack,
};
pub use process::{CommandOutput, CommandRunner, SystemRunner};
pub use restore::{OverwritePolicy, RestoreOptions, RestorePlan, RestoreReport};
pub use scanner::DEFAULT_USER_DIRS;
