//! Command line surface and the conversion into core options.
//!
//! All path resolution happens here so `lemmigrate_core` stays free of
//! assumptions about the user's environment.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use lemmigrate_core::capture::CaptureOptions;
use lemmigrate_core::packager::ARCHIVE_EXTENSION;
use lemmigrate_core::restore::RestoreOptions;

#[derive(Debug, Parser)]
#[command(
    name = "lemmigrate",
    version,
    about = "Capture a Windows machine into one archive, and restore it onto another."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Capture this machine's apps, Wi-Fi profiles and folders into a `.lmg`.
    Capture(Capture),
    /// Restore a `.lmg` onto this machine.
    Restore(Restore),
}

#[derive(Debug, Args)]
pub struct Capture {
    /// Where to write the archive, e.g. `D:\backup.lmg`.
    #[arg(long, value_name = "PATH")]
    pub out: PathBuf,

    /// Comma-separated folders to include. Relative names are taken from your
    /// user profile, so `Documents` means `%USERPROFILE%\Documents`.
    #[arg(
        long,
        value_name = "DIRS",
        value_delimiter = ',',
        default_value = "Documents,Desktop"
    )]
    pub dirs: Vec<String>,

    /// Skip the installed app list.
    #[arg(long)]
    pub no_apps: bool,

    /// Skip Wi-Fi profiles.
    #[arg(long)]
    pub no_wifi: bool,

    /// Skip the desktop wallpaper.
    #[arg(long)]
    pub no_wallpaper: bool,
}

impl Capture {
    pub fn into_options(self) -> Result<CaptureOptions> {
        let home = user_profile()?;

        let mut directories = Vec::new();
        for name in &self.dirs {
            directories.push(resolve_directory(&home, name)?);
        }
        if directories.is_empty() {
            bail!("--dirs needs at least one folder");
        }

        Ok(CaptureOptions {
            archive_path: with_archive_extension(self.out),
            directories,
            include_apps: !self.no_apps,
            include_wifi: !self.no_wifi,
            include_wallpaper: !self.no_wallpaper,
        })
    }
}

#[derive(Debug, Args)]
pub struct Restore {
    /// The archive to restore.
    #[arg(long = "in", value_name = "PATH")]
    pub input: PathBuf,

    /// Print the plan and exit without changing anything.
    #[arg(long)]
    pub dry_run: bool,

    /// Where restored folders are written. Defaults to your user profile.
    #[arg(long, value_name = "DIR")]
    pub to: Option<PathBuf>,

    /// Replace files that already exist. Off by default.
    #[arg(long)]
    pub overwrite: bool,

    /// Do not run `winget import`.
    #[arg(long)]
    pub no_apps: bool,

    /// Do not import Wi-Fi profiles.
    #[arg(long)]
    pub no_wifi: bool,

    /// Do not change the desktop wallpaper.
    #[arg(long)]
    pub no_wallpaper: bool,
}

impl Restore {
    pub fn into_options(self) -> Result<RestoreOptions> {
        if !self.input.is_file() {
            bail!("no archive at `{}`", self.input.display());
        }

        let destination = match self.to {
            Some(destination) => destination,
            None => user_profile()?,
        };

        Ok(RestoreOptions {
            archive_path: self.input,
            destination,
            overwrite: self.overwrite,
            include_apps: !self.no_apps,
            include_wifi: !self.no_wifi,
            include_wallpaper: !self.no_wallpaper,
        })
    }
}

/// `%USERPROFILE%`, the anchor for relative folder names.
fn user_profile() -> Result<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .context("USERPROFILE is not set, so folder names cannot be resolved; pass absolute paths")
}

/// Resolves a `--dirs` entry, erroring with the full path that was tried.
fn resolve_directory(home: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        bail!("--dirs contains an empty folder name");
    }

    let candidate = if Path::new(name).is_absolute() {
        PathBuf::from(name)
    } else {
        home.join(name)
    };

    if !candidate.is_dir() {
        bail!("`{}` is not a folder", candidate.display());
    }

    Ok(candidate)
}

/// Adds the `.lmg` extension when the user did not give one.
fn with_archive_extension(path: PathBuf) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(ARCHIVE_EXTENSION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        // Catches conflicting flags and bad defaults at test time.
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_the_documented_capture_invocation() {
        let cli = Cli::try_parse_from([
            "lemmigrate",
            "capture",
            "--out",
            "D:\\backup.lmg",
            "--dirs",
            "Documents,Desktop",
        ])
        .unwrap();

        let Command::Capture(capture) = cli.command else {
            panic!("expected the capture subcommand");
        };
        assert_eq!(capture.out, PathBuf::from("D:\\backup.lmg"));
        assert_eq!(capture.dirs, vec!["Documents", "Desktop"]);
        assert!(!capture.no_apps);
        assert!(!capture.no_wifi);
    }

    #[test]
    fn capture_defaults_to_documents_and_desktop() {
        let cli = Cli::try_parse_from(["lemmigrate", "capture", "--out", "backup.lmg"]).unwrap();

        let Command::Capture(capture) = cli.command else {
            panic!("expected the capture subcommand");
        };
        assert_eq!(capture.dirs, vec!["Documents", "Desktop"]);
    }

    #[test]
    fn parses_the_documented_restore_invocation() {
        let cli = Cli::try_parse_from([
            "lemmigrate",
            "restore",
            "--in",
            "D:\\backup.lmg",
            "--dry-run",
        ])
        .unwrap();

        let Command::Restore(restore) = cli.command else {
            panic!("expected the restore subcommand");
        };
        assert_eq!(restore.input, PathBuf::from("D:\\backup.lmg"));
        assert!(restore.dry_run);
        assert!(!restore.overwrite);
        assert_eq!(restore.to, None);
    }

    #[test]
    fn rejects_an_unknown_subcommand_and_missing_required_flags() {
        assert!(Cli::try_parse_from(["lemmigrate", "migrate"]).is_err());
        assert!(Cli::try_parse_from(["lemmigrate", "capture"]).is_err());
        assert!(Cli::try_parse_from(["lemmigrate", "restore"]).is_err());
    }

    #[test]
    fn adds_the_archive_extension_only_when_missing() {
        assert_eq!(
            with_archive_extension(PathBuf::from("backup")),
            PathBuf::from("backup.lmg")
        );
        assert_eq!(
            with_archive_extension(PathBuf::from("backup.lmg")),
            PathBuf::from("backup.lmg")
        );
        // An explicit extension is respected rather than rewritten.
        assert_eq!(
            with_archive_extension(PathBuf::from("backup.tar.zst")),
            PathBuf::from("backup.tar.zst")
        );
    }

    #[test]
    fn resolves_relative_names_against_the_user_profile() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("Documents")).unwrap();

        assert_eq!(
            resolve_directory(home.path(), "Documents").unwrap(),
            home.path().join("Documents")
        );
        // Surrounding whitespace from `--dirs a, b` is tolerated.
        assert_eq!(
            resolve_directory(home.path(), "  Documents  ").unwrap(),
            home.path().join("Documents")
        );
    }

    #[test]
    fn keeps_absolute_folder_paths_as_given() {
        let other = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();

        assert_eq!(
            resolve_directory(home.path(), &other.path().to_string_lossy()).unwrap(),
            other.path()
        );
    }

    #[test]
    fn a_mistyped_folder_names_the_path_it_looked_for() {
        let home = tempfile::tempdir().unwrap();

        let error = resolve_directory(home.path(), "Dokuments")
            .unwrap_err()
            .to_string();

        assert!(error.contains("Dokuments"), "unexpected error: {error}");
        assert!(
            error.contains("is not a folder"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn rejects_an_empty_folder_name() {
        let home = tempfile::tempdir().unwrap();

        assert!(resolve_directory(home.path(), "   ").is_err());
    }
}
