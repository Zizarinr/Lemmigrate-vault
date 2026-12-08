//! `lemmigrate` command line entry point (SPEC.md §6).
//!
//! This crate is deliberately thin: argument parsing and printing only. All the
//! work lives in `lemmigrate_core`, so the Tauri GUI planned for Phase 2 drives
//! exactly the same code paths.

mod args;
mod report;

use anyhow::{Context, Result};
use clap::Parser;

use lemmigrate_core::process::SystemRunner;
use lemmigrate_core::{capture, restore};

use args::{Cli, Command};

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Capture(command) => run_capture(command),
        Command::Restore(command) => run_restore(command),
    }
}

fn run_capture(command: args::Capture) -> Result<()> {
    let options = command.into_options()?;

    println!("Capturing to {}", options.archive_path.display());
    for directory in &options.directories {
        println!("  folder  {}", directory.display());
    }
    println!();

    let report = capture::run(&options, &SystemRunner)?;
    report::print_capture(&report);

    Ok(())
}

fn run_restore(command: args::Restore) -> Result<()> {
    let dry_run = command.dry_run;
    let options = command.into_options()?;

    println!("Reading {}", options.archive_path.display());

    // Extraction and verification happen either way, so a dry run reviews the
    // exact plan a real restore would carry out.
    let prepared = restore::prepare(&options)?;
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
    let report = prepared
        .apply(&options, &SystemRunner)
        .context("the restore did not complete")?;
    report::print_restore(&report);

    Ok(())
}
