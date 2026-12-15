//! Tauri IPC command handlers bridging the Svelte 5 wizard UI to `lemmigrate-core`.

#![allow(
    clippy::needless_pass_by_value,
    reason = "Tauri command macro injection requires owned State, AppHandle, and Channel arguments"
)]

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use lemmigrate_core::capture::{self, CaptureOptions, CaptureReport, Selection};
use lemmigrate_core::estimate::{self, FolderEstimate, SourceEstimate};
use lemmigrate_core::network::{
    self, DiscoveredPeer, ReceiveOptions, ReceiveReport, SendOptions, SendReport, SenderReady,
};
use lemmigrate_core::packager::{self, ARCHIVE_EXTENSION, ArchiveSummary};
use lemmigrate_core::process::{CommandRunner, SystemRunner};
use lemmigrate_core::progress::{ProgressEvent, ProgressSink};
use lemmigrate_core::restore::{self, OverwritePolicy, RestoreOptions, RestorePlan, RestoreReport};
use lemmigrate_core::{
    CancelToken, DEFAULT_USER_DIRS, ErrorInfo, KnownFolders, ModuleDescriptor, elevation, modules,
    wifi, winget,
};

use crate::state::MigrationState;
use crate::terminal::{LogKind, TerminalLogEntry, channel_runner, send_log};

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

/// Payload sent by the Direct LAN Transfer screen to broadcast/send from the Old PC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanSendRequest {
    /// Existing `.lmg` archive path to stream. When `None` or empty, captures
    /// `directories` + `selection` into a temporary staging `.lmg` on the fly.
    pub existing_archive_path: Option<String>,
    /// Selected user directories when capturing on the fly.
    pub directories: Vec<String>,
    /// Selected system modules when capturing on the fly.
    pub selection: Selection,
    /// Optional explicit 6-digit PIN (auto-generated via CSPRNG when `None` or empty).
    pub pin: Option<String>,
    /// Whether to broadcast `_lemmigrate._tcp.local.` via mDNS.
    pub advertise_mdns: bool,
}

/// Real-time event streamed over `Channel<LanSendEvent>` during [`start_lan_send`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum LanSendEvent {
    /// Standard phase/byte progress snapshot.
    Progress(ProgressEvent),
    /// Emitted once the TCP port is bound and the 6-digit PIN + LAN IPs are ready.
    Ready(SenderReady),
}

/// Final outcome returned when [`start_lan_send`] completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanSendOutcome {
    /// Summary of the completed encrypted TCP transfer.
    pub send_report: SendReport,
    /// Capture summary if the archive was built on the fly during this session.
    pub capture_report: Option<CaptureReport>,
}

/// Payload sent by the Direct LAN Transfer screen to receive onto the New PC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanReceiveRequest {
    /// `IP:PORT` endpoint of the sender PC (from mDNS discovery or manual entry).
    pub peer_addr: String,
    /// 6-digit pairing PIN displayed on the sender PC.
    pub pin: String,
    /// Destination `.lmg` path (defaults to `%USERPROFILE%\Downloads\Lemmigrate-Transfer.lmg`).
    pub output_path: Option<String>,
}

/// Queries basic host environment details for the Welcome screen.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if the background worker fails or `%USERPROFILE%` is unset.
#[tauri::command]
pub async fn get_environment_info(
    on_log: Channel<TerminalLogEntry>,
) -> Result<EnvironmentInfo, ErrorInfo> {
    run_blocking(move || {
        send_log(&on_log, LogKind::Info, "[init] probing Windows environment");
        let home = user_profile_path()?;
        let runner = channel_runner(&on_log);
        let info = EnvironmentInfo {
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
        };
        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] host ready: {} (winget={}, wifi={})",
                info.source_os, info.winget_available, info.wifi_available
            ),
        );
        Ok(info)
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
    on_log: Channel<TerminalLogEntry>,
) -> Result<SourceEstimate, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        send_log(
            &on_log,
            LogKind::Info,
            "[scan] estimating user folders & system modules",
        );
        let home = user_profile_path()?;
        let runner = channel_runner(&on_log);
        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        let result = match directories {
            Some(list) if !list.is_empty() => {
                let paths: Vec<PathBuf> = list.into_iter().map(PathBuf::from).collect();
                estimate::estimate_source_with_progress(&paths, &runner, &sink, &cancel)
                    .map_err(ErrorInfo::from)
            }
            _ => {
                let named = estimate::standard_named_profile_paths(&home, &runner);
                estimate::estimate_named_source_with_progress(&named, &runner, &sink, &cancel)
                    .map_err(ErrorInfo::from)
            }
        }?;

        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] discovered {} files ({} bytes)",
                result.total_files, result.total_bytes
            ),
        );
        Ok(result)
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
pub async fn inspect_archive(
    archive_path: String,
    on_log: Channel<TerminalLogEntry>,
) -> Result<ArchiveSummary, ErrorInfo> {
    run_blocking(move || {
        send_log(
            &on_log,
            LogKind::Info,
            format!("[inspect] reading archive header: {archive_path}"),
        );
        let summary = packager::inspect(Path::new(&archive_path)).map_err(ErrorInfo::from)?;
        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] archive valid: {} files, {} app packages, {} Wi-Fi profiles",
                summary.user_file_count,
                summary.packages.len(),
                summary.wifi_profile_count
            ),
        );
        Ok(summary)
    })
    .await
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
    on_log: Channel<TerminalLogEntry>,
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
        let runner = channel_runner(&on_log);
        let archive_path = ensure_lmg_extension(PathBuf::from(request.archive_path.trim()));
        send_log(
            &on_log,
            LogKind::Info,
            format!(
                "[capture] creating backup archive -> {}",
                archive_path.display()
            ),
        );
        let directories: Vec<PathBuf> =
            request.directories.into_iter().map(PathBuf::from).collect();
        let folder_names = resolve_source_folder_aliases(&runner);

        let options = CaptureOptions {
            archive_path,
            directories,
            selection: request.selection,
            folder_names,
        };

        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        let report = capture::run_with_progress(&options, &runner, &sink, &cancel)
            .map_err(ErrorInfo::from)?;
        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] backup written: {} ({} files)",
                report.archive_path.display(),
                report.files
            ),
        );
        Ok(report)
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
    on_log: Channel<TerminalLogEntry>,
) -> Result<RestoreOutcome, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let runner = channel_runner(&on_log);
        let home = user_profile_path()?;
        let (destination, use_known_folders) = match request.destination {
            Some(ref custom) if !custom.trim().is_empty() => {
                let chosen = PathBuf::from(custom.trim());
                let is_default_home = same_windows_path(&chosen, &home);
                (chosen, is_default_home)
            }
            _ => (home.clone(), true),
        };

        let folder_targets = if use_known_folders {
            KnownFolders::resolve_for_target(&home, &runner)
        } else {
            BTreeMap::new()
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
            folder_targets,
        };

        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        send_log(
            &on_log,
            LogKind::Info,
            format!(
                "[verify] extracting & checking file integrity: {}",
                options.archive_path.display()
            ),
        );
        let prepared =
            restore::prepare_with_progress(&options, &sink, &cancel).map_err(ErrorInfo::from)?;

        if request.dry_run {
            send_log(
                &on_log,
                LogKind::Ok,
                format!(
                    "[ok] dry-run verification complete ({} issues)",
                    prepared.plan().issues.len()
                ),
            );
            return Ok(RestoreOutcome::DryRun {
                plan: prepared.plan().clone(),
            });
        }

        send_log(
            &on_log,
            LogKind::Info,
            "[restore] applying verified files & settings",
        );
        let plan = prepared.plan().clone();
        let report = prepared
            .apply_with_progress(&options, &runner, &sink, &cancel)
            .map_err(ErrorInfo::from)?;

        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] restore complete: {} written, {} skipped",
                report.files_written, report.files_skipped
            ),
        );
        Ok(RestoreOutcome::Applied { plan, report })
    })
    .await
}

/// Scans the local network via mDNS (`_lemmigrate._tcp.local.`) for active
/// Lemmigrate sender PCs.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if another job is active, if cancelled, or if the
/// mDNS browse socket cannot be opened.
#[tauri::command]
pub async fn scan_lan_peers(
    state: State<'_, MigrationState>,
    timeout_ms: Option<u64>,
    on_log: Channel<TerminalLogEntry>,
) -> Result<Vec<DiscoveredPeer>, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;
    let wait = Duration::from_millis(timeout_ms.unwrap_or(2400).clamp(400, 15_000));

    run_blocking(move || {
        let _guard = guard;
        send_log(
            &on_log,
            LogKind::Info,
            "[lan] scanning local network via mDNS (_lemmigrate._tcp.local.)",
        );
        let peers = network::discover_peers(wait, &cancel).map_err(ErrorInfo::from)?;
        send_log(
            &on_log,
            LogKind::Ok,
            format!("[ok] LAN scan found {} sender device(s)", peers.len()),
        );
        Ok(peers)
    })
    .await
}

/// Captures (or opens an existing `.lmg`) and serves it over encrypted TCP to a
/// peer PC on the local network using 6-digit PIN SPAKE2 authentication.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if validation fails, if cancelled, if PIN pairing
/// exceeds the attempt limit, or if capture/network I/O fails.
#[tauri::command]
pub async fn start_lan_send(
    state: State<'_, MigrationState>,
    request: LanSendRequest,
    on_event: Channel<LanSendEvent>,
    on_log: Channel<TerminalLogEntry>,
) -> Result<LanSendOutcome, ErrorInfo> {
    let existing = request
        .existing_archive_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    if existing.is_none()
        && request.directories.is_empty()
        && request.selection == Selection::none()
    {
        return Err(ErrorInfo {
            code: "empty_selection",
            message: "Select at least one folder or system category (or choose an existing .lmg) to transfer."
                .to_string(),
            detail: "Nothing was selected for Direct LAN Transfer.".to_string(),
        });
    }

    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let runner = channel_runner(&on_log);
        let pin = match request
            .pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => network::normalize_pin(explicit).map_err(ErrorInfo::from)?,
            None => network::generate_pin().map_err(ErrorInfo::from)?,
        };

        let progress_sink = |event: &ProgressEvent| {
            let _ = on_event.send(LanSendEvent::Progress(event.clone()));
        };

        let (_temp_dir, archive_path, capture_report) = stage_or_open_lan_archive(
            existing,
            request.directories,
            request.selection,
            &runner,
            &progress_sink,
            &cancel,
            &on_log,
        )?;

        let source_os = capture::detect_source_os(&runner);
        let mut send_opts = SendOptions::new(archive_path, pin, source_os);
        send_opts.bind_addr = SocketAddr::from(([0, 0, 0, 0], 0));
        send_opts.advertise_mdns = request.advertise_mdns;

        let ready_cb = |ready: &SenderReady| {
            send_log(
                &on_log,
                LogKind::Info,
                format!(
                    "[lan] listening on port {} (mDNS={}) — waiting for receiver PIN",
                    ready.bind_port, ready.mdns_active
                ),
            );
            let _ = on_event.send(LanSendEvent::Ready(ready.clone()));
        };

        let send_report =
            network::send_archive_with_progress(&send_opts, &ready_cb, &progress_sink, &cancel)
                .map_err(ErrorInfo::from)?;
        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] LAN transfer finished -> {} ({} bytes)",
                send_report.peer_addr, send_report.bytes_streamed
            ),
        );

        Ok(LanSendOutcome {
            send_report,
            capture_report,
        })
    })
    .await
}

fn stage_or_open_lan_archive<R>(
    existing: Option<PathBuf>,
    directories: Vec<String>,
    selection: Selection,
    runner: &R,
    progress_sink: &dyn ProgressSink,
    cancel: &CancelToken,
    on_log: &Channel<TerminalLogEntry>,
) -> Result<(Option<tempfile::TempDir>, PathBuf, Option<CaptureReport>), ErrorInfo>
where
    R: CommandRunner,
{
    if let Some(path) = existing {
        send_log(
            on_log,
            LogKind::Info,
            format!("[lan] using existing archive: {}", path.display()),
        );
        return Ok((None, path, None));
    }

    send_log(
        on_log,
        LogKind::Info,
        "[lan] staging live backup archive before transfer",
    );
    let temp = tempfile::tempdir().map_err(|err| ErrorInfo {
        code: "io_error",
        message: "Could not create temporary staging directory for LAN transfer.".to_string(),
        detail: err.to_string(),
    })?;
    let staged_lmg = temp.path().join("lemmigrate-lan-staging.lmg");
    let dir_paths: Vec<PathBuf> = directories.into_iter().map(PathBuf::from).collect();

    let cap_opts = CaptureOptions {
        archive_path: staged_lmg.clone(),
        directories: dir_paths,
        selection,
        folder_names: resolve_source_folder_aliases(runner),
    };
    let report = capture::run_with_progress(&cap_opts, runner, progress_sink, cancel)
        .map_err(ErrorInfo::from)?;
    Ok((Some(temp), staged_lmg, Some(report)))
}

/// Connects to a sender PC on the local network, authenticates with the 6-digit
/// PIN via SPAKE2, and downloads (or resumes) its `.lmg` archive with SHA-256
/// verification.
///
/// # Errors
///
/// Returns [`ErrorInfo`] if connecting fails, the PIN is rejected, cancellation
/// is requested, or the archive fails SHA-256 verification.
#[tauri::command]
pub async fn start_lan_receive(
    state: State<'_, MigrationState>,
    request: LanReceiveRequest,
    on_event: Channel<ProgressEvent>,
    on_log: Channel<TerminalLogEntry>,
) -> Result<ReceiveReport, ErrorInfo> {
    let (cancel, guard) = state.start_job()?;

    run_blocking(move || {
        let _guard = guard;
        let runner = channel_runner(&on_log);
        let output_path = match request.output_path {
            Some(ref custom) if !custom.trim().is_empty() => {
                ensure_lmg_extension(PathBuf::from(custom.trim()))
            }
            _ => default_lan_download_path(&runner)?,
        };

        send_log(
            &on_log,
            LogKind::Info,
            format!(
                "[lan] connecting to {} -> saving to {}",
                request.peer_addr,
                output_path.display()
            ),
        );
        let options = ReceiveOptions::new(request.peer_addr, request.pin, output_path);
        let sink = |event: &ProgressEvent| {
            let _ = on_event.send(event.clone());
        };

        let report = network::receive_archive_with_progress(&options, &sink, &cancel)
            .map_err(ErrorInfo::from)?;
        send_log(
            &on_log,
            LogKind::Ok,
            format!(
                "[ok] received & verified {} ({} bytes)",
                report.output_path.display(),
                report.bytes_received
            ),
        );
        Ok(report)
    })
    .await
}

fn default_lan_download_path(runner: &impl CommandRunner) -> Result<PathBuf, ErrorInfo> {
    let home = user_profile_path()?;
    let known = KnownFolders::resolve_for_target(&home, runner);
    let downloads = known
        .get("Downloads")
        .cloned()
        .unwrap_or_else(|| home.join("Downloads"));
    let dir = if std::fs::metadata(&downloads).is_ok_and(|m| m.is_dir()) {
        downloads
    } else {
        home
    };
    Ok(dir.join("Lemmigrate-Transfer.lmg"))
}

fn resolve_source_folder_aliases(runner: &impl CommandRunner) -> BTreeMap<PathBuf, String> {
    let Ok(home) = user_profile_path() else {
        return BTreeMap::new();
    };
    let known = KnownFolders::resolve_for_source(&home, runner);
    let mut aliases = BTreeMap::new();
    for (canonical, path) in known.ordered_paths() {
        aliases.insert(path, canonical);
    }
    aliases
}

fn same_windows_path(left: &Path, right: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    norm(left) == norm(right)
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
