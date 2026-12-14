//! Command line surface and conversion into [`lemmigrate_core`] options.
//!
//! All host environment resolution (`%USERPROFILE%`, default profile folders)
//! happens here so `lemmigrate_core` stays free of implicit environment lookups.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use lemmigrate_core::capture::{CaptureOptions, Selection};
use lemmigrate_core::packager::ARCHIVE_EXTENSION;
use lemmigrate_core::process::CommandRunner;
use lemmigrate_core::restore::{OverwritePolicy, RestoreOptions};
use lemmigrate_core::{DEFAULT_USER_DIRS, KnownFolders, estimate};

/// Top-level `lemmigrate` CLI parser.
#[derive(Debug, Parser)]
#[command(
    name = "lemmigrate",
    version,
    about = "Capture a Windows machine into one archive, inspect it, and restore it onto another."
)]
pub struct Cli {
    /// Subcommand to execute.
    #[command(subcommand)]
    pub command: Command,
}

/// Supported CLI subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Scan this machine and estimate migratable folder sizes before capturing.
    Estimate(Estimate),
    /// Capture this machine's apps, Wi-Fi profiles, wallpaper and folders into a `.lmg`.
    Capture(Capture),
    /// Preview the contents of a `.lmg` archive instantly without extracting files.
    Inspect(Inspect),
    /// Restore a `.lmg` onto this machine.
    Restore(Restore),
    /// Capture (or load) an archive and stream it directly to another PC over LAN/Wi-Fi.
    Send(Send),
    /// Discover a sender PC on LAN/Wi-Fi, pair via 6-digit PIN, and receive (or restore) its archive.
    Receive(Receive),
}

/// Arguments for `lemmigrate estimate`.
#[derive(Debug, Args)]
pub struct Estimate {
    /// Comma-separated folders to size. Relative names resolve against
    /// `%USERPROFILE%`. When omitted, all 6 standard profile folders are sized.
    #[arg(long, value_name = "DIRS", value_delimiter = ',')]
    pub dirs: Option<Vec<String>>,
}

impl Estimate {
    /// Resolves candidate folders to size against `%USERPROFILE%`.
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` is unset or an explicit folder entry
    /// is empty.
    pub fn resolve_paths(&self) -> Result<Vec<PathBuf>> {
        let home = user_profile()?;
        self.resolve_paths_with_home(&home)
    }

    /// Resolves `(display_name, path)` pairs against `%USERPROFILE%`, consulting
    /// Windows `User Shell Folders` via `runner` when `--dirs` is omitted.
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` is unset or `--dirs` contains an
    /// empty entry.
    pub fn resolve_named_paths(
        &self,
        runner: &dyn CommandRunner,
    ) -> Result<Vec<(String, PathBuf)>> {
        let home = user_profile()?;
        if self.dirs.is_none() {
            return Ok(estimate::standard_named_profile_paths(&home, runner));
        }
        let paths = self.resolve_paths_with_home(&home)?;
        Ok(paths
            .into_iter()
            .map(|p| {
                let name = p.file_name().map_or_else(
                    || p.display().to_string(),
                    |leaf| leaf.to_string_lossy().into_owned(),
                );
                (name, p)
            })
            .collect())
    }

    /// Resolves candidate folders to size against an explicit `home` directory.
    ///
    /// Unlike `capture`, non-existent explicit or default paths are preserved so
    /// the estimate report can display `not present` alongside existing folders.
    ///
    /// # Errors
    ///
    /// Returns an error if `--dirs` contains an empty folder name.
    pub fn resolve_paths_with_home(&self, home: &Path) -> Result<Vec<PathBuf>> {
        let Some(names) = self.dirs.as_deref() else {
            return Ok(estimate::standard_profile_paths(home));
        };

        let mut paths = Vec::with_capacity(names.len());
        for raw in names {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                bail!("--dirs contains an empty folder name");
            }
            let path = if Path::new(trimmed).is_absolute() {
                PathBuf::from(trimmed)
            } else {
                home.join(trimmed)
            };
            paths.push(path);
        }
        if paths.is_empty() {
            bail!("--dirs needs at least one folder");
        }
        Ok(paths)
    }
}

/// Arguments for `lemmigrate capture`.
#[derive(Debug, Args)]
pub struct Capture {
    /// Where to write the archive, e.g. `D:\backup.lmg`.
    #[arg(long, value_name = "PATH")]
    pub out: PathBuf,

    /// Comma-separated folders to include. Relative names resolve against
    /// `%USERPROFILE%`. When omitted, existing standard profile folders
    /// (`Documents,Desktop,Pictures,Music,Videos,Downloads`) are captured.
    #[arg(long, value_name = "DIRS", value_delimiter = ',')]
    pub dirs: Option<Vec<String>>,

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
    /// Resolves CLI flags against `%USERPROFILE%` into [`CaptureOptions`].
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` is required and unset, if an
    /// explicitly passed folder does not exist, or if no folders resolve.
    pub fn into_options(self) -> Result<CaptureOptions> {
        let home = user_profile()?;
        self.into_options_with_home(&home)
    }

    /// Resolves CLI flags against `%USERPROFILE%` and Windows `User Shell Folders`
    /// (preserving canonical archive folder names for `OneDrive`/secondary-drive folders).
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` is unset or requested folders are missing.
    pub fn into_options_with_runner(self, runner: &dyn CommandRunner) -> Result<CaptureOptions> {
        let home = user_profile()?;
        self.into_options_with_known(&home, &KnownFolders::resolve_for_source(&home, runner))
    }

    /// Resolves CLI flags against an explicit profile root (used by tests and [`Self::into_options`]).
    ///
    /// # Errors
    ///
    /// Returns an error if an explicitly requested folder is missing, or if
    /// none of the default profile folders exist under `home`.
    pub fn into_options_with_home(self, home: &Path) -> Result<CaptureOptions> {
        self.into_options_with_known(home, &KnownFolders::fallback(home))
    }

    fn into_options_with_known(self, home: &Path, known: &KnownFolders) -> Result<CaptureOptions> {
        let (directories, folder_names) =
            resolve_capture_directories_with_known(home, self.dirs.as_deref(), known)?;

        Ok(CaptureOptions {
            archive_path: with_archive_extension(self.out),
            directories,
            selection: Selection {
                apps: !self.no_apps,
                wifi: !self.no_wifi,
                wallpaper: !self.no_wallpaper,
            },
            folder_names,
        })
    }
}

/// Arguments for `lemmigrate inspect`.
#[derive(Debug, Args)]
pub struct Inspect {
    /// The `.lmg` archive to inspect.
    #[arg(long = "in", value_name = "PATH")]
    pub input: PathBuf,
}

impl Inspect {
    /// Validates and returns the archive path to inspect.
    ///
    /// # Errors
    ///
    /// Returns an error if `self.input` does not exist as a file.
    pub fn validated_path(&self) -> Result<&Path> {
        if !self.input.is_file() {
            bail!("no archive at `{}`", self.input.display());
        }
        Ok(&self.input)
    }
}

/// Arguments for `lemmigrate restore`.
#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "clap CLI parser struct maps 1:1 to user-facing boolean switches before converting to RestoreOptions"
)]
pub struct Restore {
    /// The archive to restore.
    #[arg(long = "in", value_name = "PATH")]
    pub input: PathBuf,

    /// Print the verified plan and exit without changing anything.
    #[arg(long)]
    pub dry_run: bool,

    /// Where restored folders are written. Defaults to your user profile.
    #[arg(long, value_name = "DIR")]
    pub to: Option<PathBuf>,

    /// Replace files that already exist. Off by default.
    #[arg(long)]
    pub overwrite: bool,

    /// Request Administrator privileges once via UAC before restoring apps and Wi-Fi.
    #[arg(long)]
    pub elevate: bool,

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
    /// Converts CLI flags into [`RestoreOptions`].
    ///
    /// # Errors
    ///
    /// Returns an error if the archive file does not exist or `%USERPROFILE%`
    /// cannot be resolved when `--to` is omitted.
    pub fn into_options(self) -> Result<RestoreOptions> {
        self.into_options_internal(None)
    }

    /// Converts CLI flags into [`RestoreOptions`], resolving Windows `User Shell Folders`
    /// when `--to` is omitted.
    ///
    /// # Errors
    ///
    /// Returns an error if the archive file does not exist or `%USERPROFILE%`
    /// cannot be resolved when `--to` is omitted.
    pub fn into_options_with_runner(self, runner: &dyn CommandRunner) -> Result<RestoreOptions> {
        self.into_options_internal(Some(runner))
    }

    fn into_options_internal(self, runner: Option<&dyn CommandRunner>) -> Result<RestoreOptions> {
        if !self.input.is_file() {
            bail!("no archive at `{}`", self.input.display());
        }

        let (destination, folder_targets) = if let Some(destination) = self.to {
            (destination, BTreeMap::new())
        } else {
            let home = user_profile()?;
            let targets = runner
                .map(|r| KnownFolders::resolve_for_target(&home, r))
                .unwrap_or_default();
            (home, targets)
        };

        let overwrite = if self.overwrite {
            OverwritePolicy::Overwrite
        } else {
            OverwritePolicy::SkipExisting
        };

        Ok(RestoreOptions {
            archive_path: self.input,
            destination,
            overwrite,
            selection: Selection {
                apps: !self.no_apps,
                wifi: !self.no_wifi,
                wallpaper: !self.no_wallpaper,
            },
            folder_targets,
        })
    }
}

/// Arguments for `lemmigrate send` (Direct LAN Sender / Old PC).
#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "clap CLI parser struct maps 1:1 to user-facing boolean switches"
)]
pub struct Send {
    /// Existing `.lmg` archive to send. When omitted, Lemmigrate captures this
    /// machine into a temporary staging archive first (zero USB drive needed).
    #[arg(long = "in", value_name = "PATH")]
    pub input: Option<PathBuf>,

    /// Explicit 6-digit pairing PIN (e.g. `482910`). Generated randomly when omitted.
    #[arg(long, value_name = "PIN")]
    pub pin: Option<String>,

    /// TCP port to listen on (`0` lets Windows pick an available port).
    #[arg(long, default_value_t = 0)]
    pub port: u16,

    /// Disable multicast mDNS announcement (use direct IP:PORT only).
    #[arg(long)]
    pub no_mdns: bool,

    /// Comma-separated folders to capture when `--in` is omitted.
    #[arg(long, value_name = "DIRS", value_delimiter = ',')]
    pub dirs: Option<Vec<String>>,

    /// Skip the installed app list when capturing on the fly.
    #[arg(long)]
    pub no_apps: bool,

    /// Skip Wi-Fi profiles when capturing on the fly.
    #[arg(long)]
    pub no_wifi: bool,

    /// Skip the desktop wallpaper when capturing on the fly.
    #[arg(long)]
    pub no_wallpaper: bool,
}

impl Send {
    /// Builds [`CaptureOptions`] into `temp_archive` when `--in` was omitted.
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` cannot be resolved or requested
    /// folders are missing.
    pub fn to_on_the_fly_capture_options(
        &self,
        temp_archive: PathBuf,
        runner: &dyn CommandRunner,
    ) -> Result<CaptureOptions> {
        let home = user_profile()?;
        let known = KnownFolders::resolve_for_source(&home, runner);
        let (directories, folder_names) =
            resolve_capture_directories_with_known(&home, self.dirs.as_deref(), &known)?;
        Ok(CaptureOptions {
            archive_path: temp_archive,
            directories,
            selection: Selection {
                apps: !self.no_apps,
                wifi: !self.no_wifi,
                wallpaper: !self.no_wallpaper,
            },
            folder_names,
        })
    }
}

/// Arguments for `lemmigrate receive` (Direct LAN Receiver / New PC).
#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "clap CLI parser struct maps 1:1 to user-facing boolean switches"
)]
pub struct Receive {
    /// 6-digit pairing PIN displayed on the sender PC (e.g. `482910` or `482-910`).
    #[arg(long, value_name = "PIN")]
    pub pin: String,

    /// Explicit `IP:PORT` of the sender PC. When omitted, scans mDNS on the local LAN.
    #[arg(long, value_name = "IP:PORT")]
    pub from: Option<String>,

    /// Destination path to save the received `.lmg` archive.
    /// Defaults to `Lemmigrate-Received.lmg` unless `--restore` is used without `--out`.
    #[arg(long, value_name = "PATH")]
    pub out: Option<PathBuf>,

    /// Immediately verify and restore the received archive onto this machine.
    #[arg(long)]
    pub restore: bool,

    /// Verify the received archive and print the restore plan without modifying this PC.
    #[arg(long)]
    pub dry_run: bool,

    /// Target profile root when `--restore` or `--dry-run` is active (defaults to `%USERPROFILE%`).
    #[arg(long, value_name = "DIR")]
    pub to: Option<PathBuf>,

    /// Replace existing files at destination during `--restore`.
    #[arg(long)]
    pub overwrite: bool,

    /// Request Administrator privileges once via UAC before restoring apps and Wi-Fi.
    #[arg(long)]
    pub elevate: bool,

    /// Do not run `winget import` during `--restore`.
    #[arg(long)]
    pub no_apps: bool,

    /// Do not import Wi-Fi profiles during `--restore`.
    #[arg(long)]
    pub no_wifi: bool,

    /// Do not apply the desktop wallpaper during `--restore`.
    #[arg(long)]
    pub no_wallpaper: bool,
}

impl Receive {
    /// Builds [`RestoreOptions`] for a freshly downloaded `archive_path`.
    ///
    /// # Errors
    ///
    /// Returns an error if `%USERPROFILE%` is unset when `--to` is omitted.
    pub fn to_restore_options(
        &self,
        archive_path: PathBuf,
        runner: &dyn CommandRunner,
    ) -> Result<RestoreOptions> {
        let (destination, folder_targets) = if let Some(dir) = &self.to {
            (dir.clone(), BTreeMap::new())
        } else {
            let home = user_profile()?;
            let targets = KnownFolders::resolve_for_target(&home, runner);
            (home, targets)
        };
        let overwrite = if self.overwrite {
            OverwritePolicy::Overwrite
        } else {
            OverwritePolicy::SkipExisting
        };
        Ok(RestoreOptions {
            archive_path,
            destination,
            overwrite,
            selection: Selection {
                apps: !self.no_apps,
                wifi: !self.no_wifi,
                wallpaper: !self.no_wallpaper,
            },
            folder_targets,
        })
    }
}

/// Filters `argv` (including `argv[0]`) down to the arguments to pass to an
/// elevated child invocation, stripping `--elevate` so the child runs directly.
#[must_use]
pub fn forwarded_elevated_args<I>(raw_args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = OsString>,
{
    raw_args
        .into_iter()
        .skip(1)
        .filter(|arg| arg != "--elevate")
        .collect()
}

/// `%USERPROFILE%`, the anchor for relative folder names.
fn user_profile() -> Result<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .context("USERPROFILE is not set, so folder names cannot be resolved; pass absolute paths")
}

/// Resolves either an explicit `--dirs` list (strict: every folder must exist)
/// or the standard Migration Assistant profile folder set (lenient: includes
/// every standard folder present under `home`).
///
/// # Errors
///
/// Returns an error if an explicit folder entry is empty or missing, or if no
/// standard profile folders exist when `explicit_dirs` is `None`.
pub fn resolve_capture_directories(
    home: &Path,
    explicit_dirs: Option<&[String]>,
) -> Result<Vec<PathBuf>> {
    let (dirs, _) =
        resolve_capture_directories_with_known(home, explicit_dirs, &KnownFolders::fallback(home))?;
    Ok(dirs)
}

fn resolve_capture_directories_with_known(
    home: &Path,
    explicit_dirs: Option<&[String]>,
    known: &KnownFolders,
) -> Result<(Vec<PathBuf>, BTreeMap<PathBuf, String>)> {
    let mut folder_names = BTreeMap::new();

    if let Some(names) = explicit_dirs {
        let mut directories = Vec::with_capacity(names.len());
        for name in names {
            let trimmed = name.trim();
            // Allow `--dirs Documents` to resolve through KnownFolders if relocated!
            if let Some((canonical, known_path)) = known
                .ordered_paths()
                .into_iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(trimmed))
                && known_path.is_dir()
            {
                folder_names.insert(known_path.clone(), canonical);
                directories.push(known_path);
                continue;
            }
            let resolved = resolve_directory(home, trimmed)?;
            if let Some(canonical) = known.canonical_name_for(&resolved) {
                folder_names.insert(resolved.clone(), canonical.to_string());
            }
            directories.push(resolved);
        }
        if directories.is_empty() {
            bail!("--dirs needs at least one folder");
        }
        return Ok((directories, folder_names));
    }

    let mut directories = Vec::new();
    for (canonical, path) in known.ordered_paths() {
        if std::fs::metadata(&path).is_ok_and(|meta| meta.is_dir()) {
            folder_names.insert(path.clone(), canonical);
            directories.push(path);
        }
    }

    if directories.is_empty() {
        bail!(
            "none of the standard user folders ({}) exist under `{}`; pass --dirs explicitly",
            DEFAULT_USER_DIRS.join(", "),
            home.display()
        );
    }

    Ok((directories, folder_names))
}

/// Resolves one explicit `--dirs` entry, erroring with the full path that was tried.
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
#[must_use]
pub fn with_archive_extension(path: PathBuf) -> PathBuf {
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
        assert_eq!(
            capture.dirs,
            Some(vec!["Documents".to_string(), "Desktop".to_string()])
        );
        assert!(!capture.no_apps);
        assert!(!capture.no_wifi);
    }

    #[test]
    fn capture_without_dirs_discovers_existing_standard_profile_folders() {
        let home = tempfile::tempdir().unwrap();
        for name in ["Documents", "Desktop", "Pictures", "Downloads"] {
            std::fs::create_dir(home.path().join(name)).unwrap();
        }
        // `Music` and `Videos` are intentionally absent and must be auto-skipped.

        let cli = Cli::try_parse_from(["lemmigrate", "capture", "--out", "backup.lmg"]).unwrap();
        let Command::Capture(capture) = cli.command else {
            panic!("expected the capture subcommand");
        };

        let options = capture.into_options_with_home(home.path()).unwrap();
        assert_eq!(
            options.directories,
            vec![
                home.path().join("Documents"),
                home.path().join("Desktop"),
                home.path().join("Pictures"),
                home.path().join("Downloads"),
            ]
        );
    }

    #[test]
    fn capture_without_dirs_errors_when_profile_has_no_standard_folders() {
        let home = tempfile::tempdir().unwrap();

        let err = resolve_capture_directories(home.path(), None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("none of the standard user folders"),
            "unexpected: {err}"
        );
    }

    #[test]
    fn parses_the_inspect_invocation() {
        let cli = Cli::try_parse_from(["lemmigrate", "inspect", "--in", "D:\\backup.lmg"]).unwrap();

        let Command::Inspect(inspect) = cli.command else {
            panic!("expected the inspect subcommand");
        };
        assert_eq!(inspect.input, PathBuf::from("D:\\backup.lmg"));
    }

    #[test]
    fn parses_the_estimate_invocation_with_and_without_dirs() {
        let default_cli = Cli::try_parse_from(["lemmigrate", "estimate"]).unwrap();
        let Command::Estimate(default_est) = default_cli.command else {
            panic!("expected estimate subcommand");
        };
        let home = tempfile::tempdir().unwrap();
        assert_eq!(
            default_est
                .resolve_paths_with_home(home.path())
                .unwrap()
                .len(),
            6
        );

        let custom_cli =
            Cli::try_parse_from(["lemmigrate", "estimate", "--dirs", "Documents,Games"]).unwrap();
        let Command::Estimate(custom_est) = custom_cli.command else {
            panic!("expected estimate subcommand");
        };
        assert_eq!(
            custom_est.resolve_paths_with_home(home.path()).unwrap(),
            vec![home.path().join("Documents"), home.path().join("Games")]
        );
    }

    #[test]
    fn parses_the_documented_restore_invocation_and_elevate_flag() {
        let cli = Cli::try_parse_from([
            "lemmigrate",
            "restore",
            "--in",
            "D:\\backup.lmg",
            "--dry-run",
            "--elevate",
        ])
        .unwrap();

        let Command::Restore(restore) = cli.command else {
            panic!("expected the restore subcommand");
        };
        assert_eq!(restore.input, PathBuf::from("D:\\backup.lmg"));
        assert!(restore.dry_run);
        assert!(restore.elevate);
        assert!(!restore.overwrite);
        assert_eq!(restore.to, None);
    }

    #[test]
    fn forwarded_elevated_args_strips_program_name_and_elevate_flag() {
        let forwarded = forwarded_elevated_args([
            OsString::from("lemmigrate.exe"),
            OsString::from("restore"),
            OsString::from("--in"),
            OsString::from("D:\\backup.lmg"),
            OsString::from("--elevate"),
            OsString::from("--overwrite"),
        ]);

        assert_eq!(
            forwarded,
            vec![
                OsString::from("restore"),
                OsString::from("--in"),
                OsString::from("D:\\backup.lmg"),
                OsString::from("--overwrite"),
            ]
        );
    }

    #[test]
    fn rejects_an_unknown_subcommand_and_missing_required_flags() {
        assert!(Cli::try_parse_from(["lemmigrate", "migrate"]).is_err());
        assert!(Cli::try_parse_from(["lemmigrate", "capture"]).is_err());
        assert!(Cli::try_parse_from(["lemmigrate", "inspect"]).is_err());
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

    #[test]
    fn parses_send_and_receive_lan_subcommands() {
        let send_cli = Cli::try_parse_from([
            "lemmigrate",
            "send",
            "--pin",
            "482-910",
            "--port",
            "51234",
            "--no-wifi",
        ])
        .unwrap();
        let Command::Send(send) = send_cli.command else {
            panic!("expected send subcommand");
        };
        assert_eq!(send.pin.as_deref(), Some("482-910"));
        assert_eq!(send.port, 51234);
        assert!(send.no_wifi);
        assert!(send.input.is_none());

        let recv_cli = Cli::try_parse_from([
            "lemmigrate",
            "receive",
            "--pin",
            "482910",
            "--from",
            "192.168.1.24:51234",
            "--restore",
            "--dry-run",
        ])
        .unwrap();
        let Command::Receive(recv) = recv_cli.command else {
            panic!("expected receive subcommand");
        };
        assert_eq!(recv.pin, "482910");
        assert_eq!(recv.from.as_deref(), Some("192.168.1.24:51234"));
        assert!(recv.restore);
        assert!(recv.dry_run);
    }
}
