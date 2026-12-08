//! Core engine for LemmeGrate — the declarative Windows migration tool.
//!
//! Phase 1 scope (see SPEC.md §7):
//!
//! | Module      | Task | Status |
//! |-------------|------|--------|
//! | [`hasher`]  | 2    | done   |
//! | [`manifest`]| 2    | done   |
//! | [`process`] | 3    | done   |
//! | [`winget`]  | 3    | done   |
//! | [`wifi`]    | 3    | done   |
//! | [`packager`]| 4    | done   |
//! | [`scanner`] | 5    | done   |
//! | [`capture`] | 5    | done   |
//! | [`restore`] | 5    | done   |
//! | [`wallpaper`] | §4 | done |
//!
//! Two rules hold throughout:
//!
//! - External tools are never invoked directly. They go through
//!   [`process::CommandRunner`], which keeps command lines and output parsing
//!   testable off a real Windows host.
//! - The user's files are never copied into a staging directory. They are
//!   hashed in place by [`scanner`] and streamed into the archive by
//!   [`packager::pack_entries`], so a migration does not need twice the disk.

pub mod capture;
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

pub use capture::{CaptureOptions, CaptureReport, StepStatus};
pub use manifest::{FileEntry, Manifest, SCHEMA_VERSION, VerificationIssue};
pub use packager::{PackSummary, pack, unpack};
pub use process::{CommandOutput, CommandRunner, SystemRunner};
pub use restore::{RestoreOptions, RestorePlan, RestoreReport};
