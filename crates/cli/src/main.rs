//! `lemmigrate` binary entry point (SPEC.md §6).

use std::ffi::OsString;

use anyhow::Result;
use clap::Parser;

use lemmigrate_cli::args::Cli;
use lemmigrate_core::process::SystemRunner;

fn main() -> Result<()> {
    let raw_args: Vec<OsString> = std::env::args_os().collect();
    let cli = Cli::parse_from(&raw_args);
    lemmigrate_cli::execute(cli, &SystemRunner, &raw_args)
}
