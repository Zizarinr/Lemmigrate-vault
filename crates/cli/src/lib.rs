//! Library entry point for the `lemmigrate` CLI.
//!
//! Splitting command dispatch into `lib.rs` (with a thin `main.rs`) keeps the
//! full CLI workflow directly exercisable from integration tests under `tests/`.

pub mod args;
pub mod report;

use std::ffi::OsString;

use anyhow::{Context, Result};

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
    }
}

fn run_estimate(command: &args::Estimate, runner: &dyn CommandRunner) -> Result<()> {
    let directories = command.resolve_paths()?;
    let progress = TerminalProgress::stderr();
    let cancel = CancelToken::new();

    let summary = estimate::estimate_source_with_progress(&directories, runner, &progress, &cancel);
    progress.clear();

    let summary = summary?;
    report::print_estimate(&summary);
    Ok(())
}

fn run_capture(command: args::Capture, runner: &dyn CommandRunner) -> Result<()> {
    let options = command.into_options()?;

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
    let options = command.into_options()?;

    let needs_system_privileges = !dry_run && (options.selection.apps || options.selection.wifi);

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
