//! Core engine for Lemmigrate — the declarative Windows migration tool.
//!
//! All migration logic lives in this crate so that both `lemmigrate-cli` and
//! graphical frontends (such as the Tauri v2 Migration Assistant wizard) drive
//! the exact same discovery, capture, verification, and restore code paths.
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
pub mod estimate;
pub mod hasher;
pub mod known_folders;
pub mod manifest;
pub mod modules;
pub mod network;
pub mod packager;
pub mod process;
pub mod progress;
pub mod restore;
pub mod scanner;
pub mod timestamp;
pub mod wallpaper;
pub mod wifi;
pub mod winget;

pub use capture::{CaptureOptions, CaptureReport, Selection, StepStatus};
pub use error::{Error, ErrorInfo, Result};
pub use estimate::{
    FolderEstimate, SourceEstimate, estimate_folder, estimate_named_source_with_progress,
    estimate_source, estimate_source_with_progress, standard_named_profile_paths,
    standard_profile_paths,
};
pub use known_folders::{KnownFolders, RESCUE_DIR_NAME};
pub use manifest::{FileEntry, Manifest, SCHEMA_VERSION, VerificationIssue};
pub use modules::{ModuleDescriptor, ModuleId};
pub use packager::{
    ArchiveSummary, FolderSummary, PackSummary, inspect, pack, pack_with_progress, read_manifest,
    unpack, unpack_with_progress,
};
pub use process::{CommandOutput, CommandRunner, SystemRunner};
pub use progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};
pub use restore::{FolderRedirect, OverwritePolicy, RestoreOptions, RestorePlan, RestoreReport};
pub use scanner::DEFAULT_USER_DIRS;
