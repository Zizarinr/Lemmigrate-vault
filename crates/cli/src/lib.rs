//! Library entry point for the `lemmigrate` CLI.
//!
//! Splitting command dispatch into `lib.rs` (with a thin `main.rs`) keeps the
//! full CLI workflow directly exercisable from integration tests under `tests/`.

pub mod args;
pub mod report;

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use lemmigrate_core::network::{self, ReceiveOptions, SendOptions};
use lemmigrate_core::process::CommandRunner;
use lemmigrate_core::progress::CancelToken;
use lemmigrate_core::{capture, elevation, estimate, packager, restore};

use args::{Cli, Command};
use report::TerminalProgress;

/// Executes a parsed [`Cli`] command using `runner` for external OS invocations.
///
/// # Errors
///
/// Returns an error if arguments fail validation, if elevation is requested and
/// declined, if archive verification fails, or if capture/restore I/O fails.
pub fn execute(cli: Cli, runner: &dyn CommandRunner, raw_args: &[OsString]) -> Result<()> {
    match cli.command {
        Command::Estimate(command) => run_estimate(&command, runner),
        Command::Capture(command) => run_capture(command, runner),
        Command::Inspect(command) => run_inspect(&command),
        Command::Restore(command) => run_restore(command, runner, raw_args),
        Command::Send(command) => run_send(&command, runner),
        Command::Receive(command) => run_receive(&command, runner, raw_args),
    }
}

fn run_estimate(command: &args::Estimate, runner: &dyn CommandRunner) -> Result<()> {
    let named_dirs = command.resolve_named_paths(runner)?;
    let progress = TerminalProgress::stderr();
    let cancel = CancelToken::new();

    let summary =
        estimate::estimate_named_source_with_progress(&named_dirs, runner, &progress, &cancel);
    progress.clear();

    let summary = summary?;
    report::print_estimate(&summary);
    Ok(())
}

fn run_capture(command: args::Capture, runner: &dyn CommandRunner) -> Result<()> {
    let options = command.into_options_with_runner(runner)?;

    println!("Capturing to {}", options.archive_path.display());
    for directory in &options.directories {
        println!("  folder  {}", directory.display());
    }
    println!();

    let progress = TerminalProgress::stderr();
    let cancel = CancelToken::new();
    let report = capture::run_with_progress(&options, runner, &progress, &cancel);
    progress.clear();

    let report = report?;
    report::print_capture(&report);

    Ok(())
}

fn run_inspect(command: &args::Inspect) -> Result<()> {
    let path = command.validated_path()?;
    let summary = packager::inspect(path)?;
    report::print_inspect(path, &summary);
    Ok(())
}

fn run_restore(
    command: args::Restore,
    runner: &dyn CommandRunner,
    raw_args: &[OsString],
) -> Result<()> {
    let dry_run = command.dry_run;
    let request_elevate = command.elevate;
    let options = command.into_options_with_runner(runner)?;

    let needs_system_privileges = !dry_run && options.selection.any_requires_admin();

    if needs_system_privileges && !elevation::is_elevated(runner) {
        if request_elevate {
            let exe = std::env::current_exe()
                .context("failed to locate the current lemmigrate executable for UAC elevation")?;
            let forwarded = args::forwarded_elevated_args(raw_args.iter().cloned());
            println!("Requesting Administrator privileges via UAC...");
            elevation::relaunch_elevated(runner, &exe, &forwarded)?;
            return Ok(());
        }

        println!(
            "Note: running without Administrator privileges. \
             `winget` may prompt per installer, and Wi-Fi profiles will fall back \
             to the current user if needed. Pass --elevate to authorize once up front.\n"
        );
    }

    println!("Reading {}", options.archive_path.display());

    let progress = TerminalProgress::stderr();
    let cancel = CancelToken::new();

    // Extraction and verification happen either way, so a dry run reviews the
    // exact plan a real restore would carry out.
    let prepared = restore::prepare_with_progress(&options, &progress, &cancel);
    progress.clear();
    let prepared = prepared?;

    report::print_plan(prepared.plan(), &options, dry_run);

    if dry_run {
        return Ok(());
    }

    if !prepared.plan().is_verified() {
        anyhow::bail!(
            "archive failed verification; refusing to restore. \
             Re-run with --dry-run to see the affected files."
        );
    }

    println!("\nRestoring...");
    let report = prepared.apply_with_progress(&options, runner, &progress, &cancel);
    progress.clear();

    let report = report.context("the restore did not complete")?;
    report::print_restore(&report);

    Ok(())
}

fn run_send(command: &args::Send, runner: &dyn CommandRunner) -> Result<()> {
    let pin = match &command.pin {
        Some(explicit) => network::normalize_pin(explicit)?,
        None => network::generate_pin()?,
    };

    // Keep `_staging_dir` alive for the duration of `run_send` when capturing on the fly.
    let (_staging_dir, archive_path) = if let Some(existing) = &command.input {
        if !existing.is_file() {
            bail!("no archive to send at `{}`", existing.display());
        }
        (None, existing.clone())
    } else {
        let temp_dir =
            tempfile::tempdir().context("failed to create temporary directory for LAN capture")?;
        let temp_archive = temp_dir.path().join("lan-transfer.lmg");
        let capture_opts = command.to_on_the_fly_capture_options(temp_archive.clone(), runner)?;

        println!("Preparing live migration archive for LAN transfer...");
        let progress = TerminalProgress::stderr();
        let cancel = CancelToken::new();
        let cap_report = capture::run_with_progress(&capture_opts, runner, &progress, &cancel);
        progress.clear();
        let cap_report = cap_report?;
        report::print_capture(&cap_report);

        (Some(temp_dir), temp_archive)
    };

    let source_os = capture::detect_source_os(runner);
    let mut send_opts = SendOptions::new(archive_path, pin, source_os);
    send_opts.bind_addr = SocketAddr::from(([0, 0, 0, 0], command.port));
    send_opts.advertise_mdns = !command.no_mdns;

    let progress = TerminalProgress::stderr();
    let cancel = CancelToken::new();
    let send_result = network::send_archive_with_progress(
        &send_opts,
        &|ready| {
            progress.clear();
            report::print_sender_ready(ready);
        },
        &progress,
        &cancel,
    );
    progress.clear();

    let send_report = send_result?;
    report::print_send_report(&send_report);
    Ok(())
}

fn run_receive(
    command: &args::Receive,
    runner: &dyn CommandRunner,
    raw_args: &[OsString],
) -> Result<()> {
    let run_restore_after = command.restore || command.dry_run;

    // If `--restore --elevate` was requested without `--dry-run`, elevate up front
    // BEFORE downloading multi-gigabyte data so we don't transfer twice!
    if run_restore_after
        && !command.dry_run
        && command.elevate
        && (!command.no_apps || !command.no_wifi)
        && !elevation::is_elevated(runner)
    {
        let exe = std::env::current_exe()
            .context("failed to locate the current lemmigrate executable for UAC elevation")?;
        let forwarded = args::forwarded_elevated_args(raw_args.iter().cloned());
        println!("Requesting Administrator privileges via UAC...");
        elevation::relaunch_elevated(runner, &exe, &forwarded)?;
        return Ok(());
    }

    let cancel = CancelToken::new();
    let peer_addr = if let Some(explicit) = &command.from {
        explicit.clone()
    } else {
        println!("Scanning local network (mDNS) for Lemmigrate senders...");
        let peers = network::discover_peers(Duration::from_millis(2800), &cancel)?;
        match peers.as_slice() {
            [] => {
                bail!(
                    "no Lemmigrate sender discovered via mDNS on this network. \
                     Pass `--from <IP:PORT>` using the direct IP shown on the sender PC."
                );
            }
            [single] => {
                let endpoint = single
                    .preferred_endpoint()
                    .context("discovered peer advertised no reachable IPv4 address")?;
                println!(
                    "Found {} ({}) at {endpoint}",
                    single.device_name, single.source_os
                );
                endpoint
            }
            many => {
                println!("Multiple Lemmigrate senders found on this network:");
                for peer in many {
                    if let Some(ep) = peer.preferred_endpoint() {
                        println!(
                            "  - {} ({}) -> --from {ep}",
                            peer.device_name, peer.source_os
                        );
                    }
                }
                bail!("re-run with `--from <IP:PORT>` to choose which sender to pair with");
            }
        }
    };

    let (_temp_dir, output_path) = match (&command.out, run_restore_after) {
        (Some(explicit), _) => (None, args::with_archive_extension(explicit.clone())),
        (None, true) => {
            let temp = tempfile::tempdir()
                .context("failed to create temporary folder for received archive")?;
            let path = temp.path().join("received.lmg");
            (Some(temp), path)
        }
        (None, false) => (None, PathBuf::from("Lemmigrate-Received.lmg")),
    };

    let recv_opts = ReceiveOptions::new(peer_addr, command.pin.clone(), output_path.clone());
    let progress = TerminalProgress::stderr();
    let recv_result = network::receive_archive_with_progress(&recv_opts, &progress, &cancel);
    progress.clear();

    let recv_report = recv_result?;
    report::print_receive_report(&recv_report);

    if !run_restore_after {
        return Ok(());
    }

    let restore_opts = command.to_restore_options(output_path, runner)?;
    let prepared = restore::prepare_with_progress(&restore_opts, &progress, &cancel);
    progress.clear();
    let prepared = prepared?;

    report::print_plan(prepared.plan(), &restore_opts, command.dry_run);
    if command.dry_run {
        return Ok(());
    }
    if !prepared.plan().is_verified() {
        bail!("received archive failed inner manifest SHA-256 verification; refusing to restore");
    }

    println!("\nRestoring...");
    let restore_res = prepared.apply_with_progress(&restore_opts, runner, &progress, &cancel);
    progress.clear();
    let restore_report = restore_res.context("the restore did not complete")?;
    report::print_restore(&restore_report);
    Ok(())
}
