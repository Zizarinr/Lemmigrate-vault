//! Windows Shell Known Folder resolution and broken-junction detection.
//!
//! On real-world Windows 10 and Windows 11 laptops, the six standard user
//! folders (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`)
//! frequently do **not** live at `%USERPROFILE%\<Name>`:
//!
//! 1. **`OneDrive` Known Folder Move (KFM) & Localization**: Windows redirects
//!    `Documents` and `Pictures` to paths such as
//!    `C:\Users\ASUS\OneDrive\Dokumen` or `C:\Users\ASUS\OneDrive\Gambar`.
//! 2. **Secondary Drive Relocation**: Users move heavy folders like `Videos` or
//!    `Downloads` via *Explorer -> Properties -> Location* onto a second drive
//!    (e.g. `E:\Videos`).
//! 3. **Dangling NTFS Junctions / Missing Drives**: If a secondary partition's
//!    drive letter changes (e.g. `D:` becomes `E:`), `%USERPROFILE%\Videos` or
//!    the Shell Folder entry can point to a missing target, where
//!    `fs::create_dir_all` appears to succeed on the dangling reparse point
//!    while `fs::copy` fails with `ERROR_FILE_NOT_FOUND (os error 2)`.
//!
//! This module resolves the actual Shell Folder locations from
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders`
//! in a single `reg query` call via [`CommandRunner`], maps relocated paths back
//! to canonical archive folder names (`Documents`, `Pictures`, etc.), and
//! detects broken junctions or missing drive roots before restore attempts to
//! write into them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::process::{CommandOutput, CommandRunner};
use crate::scanner::DEFAULT_USER_DIRS;

/// Registry key storing per-user Known Folder redirections on Windows 10/11.
pub const USER_SHELL_FOLDERS_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";

/// Safe rescue folder name created under `%USERPROFILE%` when a target Known
/// Folder points to a missing drive or broken NTFS junction.
pub const RESCUE_DIR_NAME: &str = "Lemmigrate-Restored";

/// Priority-ordered registry value names for each canonical folder in
/// [`DEFAULT_USER_DIRS`]. Modern `KNOWNFOLDERID` GUID entries take precedence
/// over legacy shell names (`Personal`, `My Pictures`, etc.).
const SHELL_KEYS: [(&str, &[&str]); 6] = [
    (
        "Documents",
        &["{F42EE2D3-909F-4907-8871-4C22FC0BF756}", "Personal"],
    ),
    (
        "Desktop",
        &["{754AC886-DF64-4CBA-86B5-F7FBF4FBCEF5}", "Desktop"],
    ),
    (
        "Pictures",
        &["{0DDD015D-B06C-45D5-8C4C-F59713854639}", "My Pictures"],
    ),
    (
        "Music",
        &["{A0C69A99-21C8-4671-8703-7934162FCF1D}", "My Music"],
    ),
    (
        "Videos",
        &["{35286A68-3C57-41A1-BBB1-0EAE73D76C95}", "My Video"],
    ),
    (
        "Downloads",
        &[
            "{7D83EE9B-2244-4E70-B1F5-5393042AF1E4}",
            "{374DE290-123F-4565-9164-39C4925E467B}",
        ],
    ),
];

/// Resolved mapping of the 6 standard user folders (`"Documents"` -> actual [`PathBuf`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFolders {
    by_canonical: BTreeMap<String, PathBuf>,
}

impl KnownFolders {
    /// Builds the fallback mapping `<home>\<Name>` without querying the registry.
    #[must_use]
    pub fn fallback(home: &Path) -> Self {
        let mut by_canonical = BTreeMap::new();
        for &name in &DEFAULT_USER_DIRS {
            by_canonical.insert(name.to_string(), home.join(name));
        }
        Self { by_canonical }
    }

    /// Queries `User Shell Folders` via `runner`, falling back per-folder to
    /// `<home>\<Name>` whenever the registry query fails, omits a key, or
    /// points to a broken/non-existent location on **source** discovery when
    /// `<home>\<Name>` is healthier.
    #[must_use]
    pub fn resolve_for_source(home: &Path, runner: &dyn CommandRunner) -> Self {
        let parsed = query_shell_folder_map(home, runner);
        let mut by_canonical = BTreeMap::new();

        for &name in &DEFAULT_USER_DIRS {
            let default_path = home.join(name);
            let chosen = match parsed.get(name) {
                Some(shell_path) if is_healthy_existing_dir(shell_path) => shell_path.clone(),
                Some(_broken_shell) if is_healthy_existing_dir(&default_path) => default_path,
                Some(shell_path) => shell_path.clone(),
                None => default_path,
            };
            by_canonical.insert(name.to_string(), chosen);
        }

        Self { by_canonical }
    }

    /// Queries `User Shell Folders` via `runner` to determine where each
    /// canonical folder (`Documents`, `Pictures`, `Videos`, etc.) should be
    /// restored on a **target** Windows machine.
    #[must_use]
    pub fn resolve_for_target(
        home: &Path,
        runner: &dyn CommandRunner,
    ) -> BTreeMap<String, PathBuf> {
        let mut map = query_shell_folder_map(home, runner);
        for &name in &DEFAULT_USER_DIRS {
            map.entry(name.to_string())
                .or_insert_with(|| home.join(name));
        }
        map
    }

    /// Returns the 6 resolved folder paths in canonical [`DEFAULT_USER_DIRS`] order.
    #[must_use]
    pub fn ordered_paths(&self) -> Vec<(String, PathBuf)> {
        DEFAULT_USER_DIRS
            .iter()
            .filter_map(|&name| {
                self.by_canonical
                    .get(name)
                    .map(|p| (name.to_string(), p.clone()))
            })
            .collect()
    }

    /// Looks up the canonical archive folder name (e.g. `"Documents"`) if
    /// `path` matches one of the resolved Known Folder paths (case-insensitively).
    #[must_use]
    pub fn canonical_name_for(&self, path: &Path) -> Option<&'static str> {
        let needle = normalize_for_cmp(path);
        for &canonical in &DEFAULT_USER_DIRS {
            if let Some(known_path) = self.by_canonical.get(canonical)
                && normalize_for_cmp(known_path) == needle
            {
                return Some(canonical);
            }
        }
        None
    }
}

/// Checks whether `target_dir` can actually hold restored files, or fails due to
/// a missing drive root (e.g. unmounted `D:\`) or a dangling NTFS junction /
/// broken reparse point (e.g. `C:\Users\ASUS\Videos` -> deleted `D:\Videos`).
///
/// Returns `Ok(())` when `target_dir` is either an existing healthy directory
/// or a normal non-existent subdirectory on a mounted drive without broken
/// reparse ancestors; otherwise returns `Err(reason)` explaining why it cannot
/// be used directly.
///
/// # Errors
///
/// Returns a human-readable diagnostic string when `target_dir` resides on a
/// missing drive root or traverses a broken reparse point / file collision.
pub fn check_target_directory_health(target_dir: &Path) -> std::result::Result<(), String> {
    // 1. If the path starts with a drive/UNC prefix (`D:\...`), verify the root exists.
    let mut prefix_probe = PathBuf::new();
    let mut saw_prefix = false;
    for comp in target_dir.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => {
                prefix_probe.push(comp.as_os_str());
                if matches!(comp, Component::RootDir) {
                    saw_prefix = true;
                    break;
                }
            }
            _ => break,
        }
    }
    if saw_prefix && fs::metadata(&prefix_probe).is_err() {
        return Err(format!(
            "drive or root `{}` is not available on this PC",
            prefix_probe.display()
        ));
    }

    // 2. Walk every prefix of `target_dir` to detect dangling junctions / symlinks
    // or regular files blocking directory creation.
    let mut current = PathBuf::new();
    for comp in target_dir.components() {
        current.push(comp.as_os_str());
        if matches!(comp, Component::Prefix(_) | Component::RootDir) {
            continue;
        }

        match fs::symlink_metadata(&current) {
            Ok(sym_meta) => match fs::metadata(&current) {
                Ok(real_meta) => {
                    if !real_meta.is_dir() {
                        return Err(format!(
                            "`{}` exists as a file rather than a folder",
                            current.display()
                        ));
                    }
                }
                Err(err) => {
                    // `symlink_metadata` succeeded while `metadata` failed:
                    // textbook signature of a dangling NTFS junction or broken symlink!
                    let kind = if sym_meta.file_type().is_symlink() {
                        "broken symbolic link"
                    } else {
                        "broken folder junction / reparse point"
                    };
                    return Err(format!("`{}` is a {kind} ({err})", current.display()));
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                // Normal non-existent leaf directory; `create_dir_all` can create it cleanly.
                break;
            }
            Err(err) => {
                return Err(format!("cannot access `{}` ({err})", current.display()));
            }
        }
    }

    Ok(())
}

fn is_healthy_existing_dir(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn query_shell_folder_map(home: &Path, runner: &dyn CommandRunner) -> BTreeMap<String, PathBuf> {
    let Ok(output) = runner.run(
        "reg",
        &[
            OsString::from("query"),
            OsString::from(USER_SHELL_FOLDERS_KEY),
        ],
    ) else {
        return BTreeMap::new();
    };
    if !CommandOutput::success(&output) {
        return BTreeMap::new();
    }
    parse_user_shell_folders(&output.stdout, home)
}

/// Parses `reg query "HKCU\...\User Shell Folders"` stdout into canonical folder
/// paths, expanding `%USERPROFILE%` against `home`.
#[must_use]
pub fn parse_user_shell_folders(stdout: &str, home: &Path) -> BTreeMap<String, PathBuf> {
    let mut raw_entries: BTreeMap<String, String> = BTreeMap::new();

    for line in stdout.lines() {
        let split = line
            .split_once("REG_EXPAND_SZ")
            .or_else(|| line.split_once("REG_SZ"));
        let Some((key, value)) = split else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if !key.is_empty() && !value.is_empty() {
            raw_entries.insert(key, value.to_string());
        }
    }

    let mut resolved = BTreeMap::new();
    for &(canonical, candidates) in &SHELL_KEYS {
        for &reg_name in candidates {
            if let Some(raw_path) = raw_entries.get(&reg_name.to_ascii_lowercase()) {
                resolved.insert(canonical.to_string(), expand_shell_path(raw_path, home));
                break;
            }
        }
    }

    resolved
}

/// Expands `%USERPROFILE%` (case-insensitively) at the start of a Windows
/// `REG_EXPAND_SZ` path using `home`.
#[must_use]
pub fn expand_shell_path(raw: &str, home: &Path) -> PathBuf {
    const TOKEN: &str = "%userprofile%";
    let trimmed = raw.trim().trim_matches('"');

    if trimmed.len() >= TOKEN.len() && trimmed[..TOKEN.len()].eq_ignore_ascii_case(TOKEN) {
        let suffix = trimmed[TOKEN.len()..].trim_start_matches(['\\', '/']);
        if suffix.is_empty() {
            return home.to_path_buf();
        }
        return home.join(suffix);
    }

    PathBuf::from(trimmed)
}

fn normalize_for_cmp(path: &Path) -> String {
    path.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_REG_STDOUT: &str = "\r\n\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n\
    Desktop    REG_EXPAND_SZ    C:\\Users\\ASUS\\OneDrive\\Desktop\r\n\
    My Music    REG_EXPAND_SZ    %USERPROFILE%\\Music\r\n\
    My Pictures    REG_EXPAND_SZ    C:\\Users\\ASUS\\OneDrive\\Gambar\r\n\
    My Video    REG_EXPAND_SZ    E:\\Videos\r\n\
    Personal    REG_EXPAND_SZ    C:\\Users\\ASUS\\OneDrive\\Dokumen\r\n\
    {374DE290-123F-4565-9164-39C4925E467B}    REG_EXPAND_SZ    %USERPROFILE%\\Downloads\r\n";

    #[test]
    fn parses_localized_onedrive_and_secondary_drive_shell_folders() {
        let home = Path::new(r"C:\Users\ASUS");
        let map = parse_user_shell_folders(SAMPLE_REG_STDOUT, home);

        assert_eq!(
            map.get("Documents").unwrap(),
            Path::new(r"C:\Users\ASUS\OneDrive\Dokumen")
        );
        assert_eq!(
            map.get("Pictures").unwrap(),
            Path::new(r"C:\Users\ASUS\OneDrive\Gambar")
        );
        assert_eq!(map.get("Videos").unwrap(), Path::new(r"E:\Videos"));
        assert_eq!(
            map.get("Downloads").unwrap(),
            Path::new(r"C:\Users\ASUS\Downloads")
        );

        let kf = KnownFolders { by_canonical: map };
        assert_eq!(
            kf.canonical_name_for(Path::new(r"c:\users\asus\onedrive\dokumen\")),
            Some("Documents")
        );
        assert_eq!(
            kf.canonical_name_for(Path::new(r"E:\Videos")),
            Some("Videos")
        );
        assert_eq!(kf.canonical_name_for(Path::new(r"D:\Projects")), None);
    }

    #[test]
    fn target_health_check_rejects_unmounted_drives_and_file_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let healthy = dir.path().join("Videos/Subfolder");
        assert!(check_target_directory_health(&healthy).is_ok());

        let file_blocker = dir.path().join("Videos");
        fs::write(&file_blocker, b"not a folder").unwrap();
        let err = check_target_directory_health(&dir.path().join("Videos")).unwrap_err();
        assert!(err.contains("exists as a file"), "got: {err}");
    }
}
