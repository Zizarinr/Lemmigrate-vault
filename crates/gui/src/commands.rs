//! Tauri IPC command handlers bridging the Svelte 5 wizard UI to `lemmigrate-core`.

#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri command macro injection requires owned State, AppHandle, and Channel arguments"
)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use lemmigrate_core::capture::{self, CaptureOptions, CaptureReport, Selection};
use lemmigrate_core::estimate::{self, FolderEstimate, SourceEstimate};
use lemmigrate_core::packager::{self, ARCHIVE_EXTENSION, ArchiveSummary};
use lemmigrate_core::process::{CommandRunner as _, SystemRunner};
use lemmigrate_core::progress::ProgressEvent;
use lemmigrate_core::restore::{self, OverwritePolicy, RestoreOptions, RestorePlan, RestoreReport};
use lemmigrate_core::{
    DEFAULT_USER_DIRS, ErrorInfo, ModuleDescriptor, elevation, modules, wifi, winget,
};

use crate::state::MigrationState;

/// Host profile and privilege metadata loaded when the wizard boots.
#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentInfo {
    /// Detected `%USERPROFILE%` path on this Windows machine.
    pub user_profile: String,
    /// Detected OS version string (e.g. `"Windows 11 (build 26200)"`).
    pub source_os: String,
    /// Whether the GUI process currently holds an Administrator token.
    pub is_elevated: bool,
    /// Whether `winget` is installed and callable on this host.
    pub winget_available: bool,
    /// Whether Windows reports at least one wireless network interface on this host.
    pub wifi_available: bool,
    /// Canonical list of standard user profile folder names.
    pub default_folders: Vec<String>,
    /// Registered migration modules advertised by `lemmigrate-core`.
    pub modules: Vec<ModuleDescriptor>,
}

/// Payload sent by the Backup setup screen to initiate an archive capture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureRequest {
    /// Destination `.lmg` file path chosen via the native Save dialog.
    pub archive_path: String,
    /// Absolute directory paths selected in the folder checklist.
    pub directories: Vec<String>,
    /// Selected system categories (`apps`, `wifi`, `wallpaper`).
    pub selection: Selection,
}

/// Payload sent by the Restore setup screen to preview (`dry_run`) or execute a restore.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreRequest {
    /// Source `.lmg` file path chosen via the native Open dialog.
    pub archive_path: String,
    /// Target profile directory (defaults to `%USERPROFILE%` when `None` or empty).
    pub destination: Option<String>,
    /// Whether existing files at `destination` may be overwritten.
    pub overwrite: bool,
    /// When `true`, runs full extraction + SHA-256 verification without touching `destination`.
    pub dry_run: bool,
    /// Selected system categories (`apps`, `wifi`, `wallpaper`).
    pub selection: Selection,
}

/// Result returned to the frontend when a restore operation completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum RestoreOutcome {
    /// `--dry-run` verification completed; nothing on the machine was modified.
    DryRun {
        /// Verified restore plan including any checksum issues.
        plan: RestorePlan,
    },
    /// Full restore completed.
    Applied {
        /// Plan that was executed.
        plan: RestorePlan,
        /// Final execution report.
        report: RestoreReport,
    },
}

/// Queries basic host environment details for the Welcome screen.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if the background worker fails or `%USERPROFILE%` is unset.
#[tauri::command]
pub async fn get_environment_info() -> Result<EnvironmentInfo, ErrorInfo> {
    run_blocking(|| {
        let home = user_profile_path()?;
        let runner = SystemRunner;
        Ok(EnvironmentInfo {
            user_profile: home.display().to_string(),
            source_os: capture::detect_source_os(&runner),
            is_elevated: elevation::is_elevated(&runner),
            winget_available: winget::is_available(&runner),
            wifi_available: wifi::is_available(&runner),
            default_folders: DEFAULT_USER_DIRS
                .iter()
                .map(|&name| name.to_string())
                .collect(),
            modules: modules::catalog(),
        })
    })
    .await
}

/// Runs fast metadata-only discovery across standard (or explicit) user folders,
/// streaming [`ProgressEvent`] updates over `on_event`.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if another job is active, `%USERPROFILE%` is unset, or
/// the user cancels discovery.
#[tauri::command]
pub async fn estimate_machine(
    state: State<'_, MigrationState>,
    directories: Option<Vec<String>>,
    on_event: Channel<ProgressEvent>,
) -> Result<SourceEstimate, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let home = user_profile_path()?;
        let paths = match directories {
            Some(list) if !list.is_empty() => list.into_iter().map(PathBuf::from).collect(),
            _ => estimate::standard_profile_paths(&home),
        };

        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        estimate::estimate_source_with_progress(&paths, &SystemRunner, &sink, &cancel)
            .map_err(ErrorInfo::from)
    })
    .await
}

/// Sizes a single custom folder added by the user in the Backup checklist.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if the worker task fails.
#[tauri::command]
pub async fn measure_folder(path: String) -> Result<FolderEstimate, ErrorInfo> {
    run_blocking(move || estimate::estimate_folder(Path::new(&path)).map_err(ErrorInfo::from)).await
}

/// Reads the leading metadata headers of a `.lmg` archive without extracting
/// user payload files.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if `archive_path` is missing, corrupted, or uses an
/// unsupported schema version.
#[tauri::command]
pub async fn inspect_archive(archive_path: String) -> Result<ArchiveSummary, ErrorInfo> {
    run_blocking(move || packager::inspect(Path::new(&archive_path)).map_err(ErrorInfo::from)).await
}

/// Executes a full backup capture on a background worker thread, streaming
/// determinate [`ProgressEvent`] updates over `on_event`.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if validation fails, if cancelled (`code == "cancelled"`),
/// or if writing the `.lmg` archive fails.
#[tauri::command]
pub async fn start_capture(
    state: State<'_, MigrationState>,
    request: CaptureRequest,
    on_event: Channel<ProgressEvent>,
) -> Result<CaptureReport, ErrorInfo> {
    if request.directories.is_empty() && request.selection == Selection::none() {
        return Err(ErrorInfo {
            code: "empty_selection",
            message: "Select at least one folder or system category to back up.".to_string(),
            detail: "Nothing was selected in the checklist.".to_string(),
        });
    }

    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let archive_path = ensure_lmg_extension(PathBuf::from(request.archive_path.trim()));
        let directories: Vec<PathBuf> =
            request.directories.into_iter().map(PathBuf::from).collect();

        let options = CaptureOptions {
            archive_path,
            directories,
            selection: request.selection,
        };

        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        capture::run_with_progress(&options, &SystemRunner, &sink, &cancel).map_err(ErrorInfo::from)
    })
    .await
}

/// Verifies (and optionally applies) a `.lmg` archive restore while streaming
/// [`ProgressEvent`] updates over `on_event`.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if extraction or SHA-256 verification fails, if
/// cancelled, or if writing restored files fails.
#[tauri::command]
pub async fn start_restore(
    state: State<'_, MigrationState>,
    request: RestoreRequest,
    on_event: Channel<ProgressEvent>,
) -> Result<RestoreOutcome, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let destination = match request.destination {
            Some(ref custom) if !custom.trim().is_empty() => PathBuf::from(custom.trim()),
            _ => user_profile_path()?,
        };

        let overwrite = if request.overwrite {
            OverwritePolicy::Overwrite
        } else {
            OverwritePolicy::SkipExisting
        };

        let options = RestoreOptions {
            archive_path: PathBuf::from(request.archive_path.trim()),
            destination,
            overwrite,
            selection: request.selection,
        };

        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        let prepared =
            restore::prepare_with_progress(&options, &sink, &cancel).map_err(ErrorInfo::from)?;

        if request.dry_run {
            return Ok(RestoreOutcome::DryRun {
                plan: prepared.plan().clone(),
            });
        }

        let plan = prepared.plan().clone();
        let report = prepared
            .apply_with_progress(&options, &SystemRunner, &sink, &cancel)
            .map_err(ErrorInfo::from)?;

        Ok(RestoreOutcome::Applied { plan, report })
    })
    .await
}

/// Signals the currently running capture, restore, or estimate job to abort.
#[tauri::command]
#[must_use]
pub fn cancel_operation(state: State<'_, MigrationState>) -> bool {
    state.cancel_active()
}

/// Spawns a new elevated instance of `lemmigrate-gui` via Windows UAC and
/// closes the current unprivileged window once UAC succeeds.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if the executable path cannot be determined or if the
/// user declines the UAC prompt.
#[tauri::command]
pub async fn relaunch_as_admin(app: AppHandle) -> Result<(), ErrorInfo> {
    run_blocking(|| {
        let exe = std::env::current_exe().map_err(|err| ErrorInfo {
            code: "io_error",
            message: "Could not determine the current application path.".to_string(),
            detail: err.to_string(),
        })?;

        let escaped = exe.to_string_lossy().replace('\'', "''");
        let script = format!("Start-Process -FilePath '{escaped}' -Verb RunAs");

        SystemRunner
            .run(
                "powershell.exe",
                &[
                    OsString::from("-NoProfile"),
                    OsString::from("-NonInteractive"),
                    OsString::from("-Command"),
                    OsString::from(script),
                ],
            )
            .map_err(ErrorInfo::from)?
            .ensure_success()
            .map_err(ErrorInfo::from)?;

        Ok(())
    })
    .await?;

    app.exit(0);
    Ok(())
}

fn user_profile_path() -> Result<PathBuf, ErrorInfo> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| ErrorInfo {
            code: "missing_userprofile",
            message: "USERPROFILE environment variable is not set.".to_string(),
            detail: "Lemmigrate requires USERPROFILE on Windows to locate user folders."
                .to_string(),
        })
}

fn ensure_lmg_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(ARCHIVE_EXTENSION)
    }
}

async fn run_blocking<T, F>(task: F) -> Result<T, ErrorInfo>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ErrorInfo> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| ErrorInfo {
            code: "worker_join_error",
            message: "Background migration worker terminated unexpectedly.".to_string(),
            detail: err.to_string(),
        })?
}
