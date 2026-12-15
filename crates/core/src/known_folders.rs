//! Windows Shell Known Folder resolution and broken-junction / broken-`OneDrive` detection.
//!
//! On real-world Windows 10 and Windows 11 laptops, the six standard user
//! folders (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`)
//! frequently do **not** live at `%USERPROFILE%\<Name>`:
//!
//! 1. **`OneDrive` Known Folder Move (KFM) & Localization**: Windows redirects
//!    `Documents`, `Pictures`, and `Videos` to paths such as
//!    `C:\Users\ASUS\OneDrive\Dokumen`, `%OneDrive%\Pictures`, or
//!    `%OneDriveConsumer%\Gambar`.
//! 2. **Orphaned / Unlinked `OneDrive` Folders**: When a user unlinks or
//!    uninstalls `OneDrive` without disabling folder backup first, two failures
//!    commonly appear:
//!    - `User Shell Folders` can be left with truncated rootless paths such as
//!      `\Pictures` or `/Videos` (missing the `%OneDrive%` parent) or unexpanded
//!      `%OneDrive%\Pictures` tokens.
//!    - The `C:\Users\<User>\OneDrive` directory itself can remain on disk as an
//!      inaccessible Cloud Sync Root (`fs::metadata` reports `is_dir() == true`,
//!      while opening/listing it via `fs::read_dir` fails because the cloud file
//!      provider is not running).
//! 3. **Secondary Drive Relocation & Dangling NTFS Junctions**: Users move heavy
//!    folders like `Videos` onto `E:\Videos`; if a drive letter changes or goes
//!    offline, `%USERPROFILE%\Videos` becomes a dangling reparse point.
//!
//! This module resolves valid Shell Folder locations from
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders`,
//! expands `%USERPROFILE%` and `%OneDrive*` variables safely, discards mutilated
//! rootless registry entries (`\Pictures`, `/Videos`), and verifies directory
//! traversability (`fs::read_dir`) so broken `OneDrive` roots are bypassed
//! automatically on both backup and restore.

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
/// Folder points to a missing drive, broken NTFS junction, or locked `OneDrive` root.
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
    /// `<home>\<Name>` (or `<home>\OneDrive\<Name>` if healthy) whenever the
    /// registry entry is missing, truncated (e.g. `\Pictures`), or points to an
    /// inaccessible `OneDrive` / broken junction directory.
    #[must_use]
    pub fn resolve_for_source(home: &Path, runner: &dyn CommandRunner) -> Self {
        let parsed = query_shell_folder_map(home, runner);
        let mut by_canonical = BTreeMap::new();

        for &name in &DEFAULT_USER_DIRS {
            let default_path = home.join(name);
            let onedrive_fallback = home.join("OneDrive").join(name);

            let chosen = match parsed.get(name) {
                Some(shell_path) if is_healthy_existing_dir(shell_path) => shell_path.clone(),
                _ if is_healthy_existing_dir(&default_path) => default_path,
                _ if is_healthy_existing_dir(&onedrive_fallback) => onedrive_fallback,
                _ => default_path,
            };
            by_canonical.insert(name.to_string(), chosen);
        }

        Self { by_canonical }
    }

    /// Queries `User Shell Folders` via `runner` to determine where each
    /// canonical folder (`Documents`, `Pictures`, `Videos`, etc.) should be
    /// restored on a **target** Windows machine.
    ///
    /// Corrupted rootless entries (such as `\Pictures` or `/Videos`) are
    /// discarded automatically during parsing so `<home>\<Name>` is used instead.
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

/// Checks whether `target_dir` can actually hold restored files, or fails due to:
/// - a truncated/rootless path (`\Pictures`, `/Videos`) or unexpanded `%VAR%` token,
/// - a missing drive root (e.g. unmounted `D:\`),
/// - a dangling NTFS junction / broken symlink, or
/// - an orphaned / inaccessible `OneDrive` Cloud Sync Root that cannot be listed.
///
/// # Errors
///
/// Returns a human-readable diagnostic string when `target_dir` cannot be safely
/// opened or created on this machine.
pub fn check_target_directory_health(target_dir: &Path) -> std::result::Result<(), String> {
    if !target_dir.is_absolute() || has_unexpanded_env_token(target_dir) {
        return Err(format!(
            "`{}` is an incomplete or unexpanded shell folder path",
            target_dir.display()
        ));
    }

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

    // 2. Walk every prefix of `target_dir` to detect dangling junctions, file
    // collisions, or inaccessible `OneDrive` sync roots.
    let mut current = PathBuf::new();
    let mut deepest_existing_dir: Option<PathBuf> = None;

    for comp in target_dir.components() {
        current.push(comp.as_os_str());
        if matches!(comp, Component::Prefix(_) | Component::RootDir) {
            deepest_existing_dir = Some(current.clone());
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
                    let comp_str = comp.as_os_str().to_string_lossy();
                    if is_onedrive_component(&comp_str)
                        && let Err(err) = fs::read_dir(&current)
                    {
                        return Err(format!(
                            "OneDrive folder `{}` is locked or inactive ({err})",
                            current.display()
                        ));
                    }
                    deepest_existing_dir = Some(current.clone());
                }
                Err(err) => {
                    let kind = if sym_meta.file_type().is_symlink() {
                        "broken symbolic link"
                    } else {
                        "broken folder junction / reparse point"
                    };
                    return Err(format!("`{}` is a {kind} ({err})", current.display()));
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                break;
            }
            Err(err) => {
                return Err(format!("cannot access `{}` ({err})", current.display()));
            }
        }
    }

    // 3. Verify the deepest existing directory ancestor can actually be opened
    // (skipping `X:\Users` itself, which on some enterprise hosts grants
    // traverse without directory-listing rights).
    if let Some(deepest) = deepest_existing_dir
        && !is_system_users_container(&deepest)
        && let Err(err) = fs::read_dir(&deepest)
    {
        return Err(format!(
            "folder `{}` cannot be opened ({err})",
            deepest.display()
        ));
    }

    Ok(())
}

/// Returns `true` only when `path` is an existing directory whose entries can
/// actually be opened/listed (rejecting dangling junctions and dead `OneDrive`
/// Cloud Filter roots).
#[must_use]
pub fn is_healthy_existing_dir(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_dir()) && fs::read_dir(path).is_ok()
}

fn is_onedrive_component(name: &str) -> bool {
    name.len() >= 8 && name[..8].eq_ignore_ascii_case("onedrive")
}

fn is_system_users_container(path: &Path) -> bool {
    let comps: Vec<Component<'_>> = path.components().collect();
    matches!(
        comps.as_slice(),
        [Component::Prefix(_), Component::RootDir, Component::Normal(leaf)]
            if leaf.to_string_lossy().eq_ignore_ascii_case("users")
    )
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
/// paths, expanding `%USERPROFILE%` and `%OneDrive*` variables while discarding
/// corrupted rootless paths (such as `\Pictures` or `/Videos`).
#[must_use]
pub fn parse_user_shell_folders(stdout: &str, home: &Path) -> BTreeMap<String, PathBuf> {
    parse_user_shell_folders_with_env(stdout, home, &|var| {
        std::env::var_os(var)
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
    })
}

fn parse_user_shell_folders_with_env(
    stdout: &str,
    home: &Path,
    lookup_env: &dyn Fn(&str) -> Option<PathBuf>,
) -> BTreeMap<String, PathBuf> {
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
            if let Some(raw_path) = raw_entries.get(&reg_name.to_ascii_lowercase())
                && let Some(valid_path) = expand_and_validate_shell_path(raw_path, home, lookup_env)
            {
                resolved.insert(canonical.to_string(), valid_path);
                break;
            }
        }
    }

    resolved
}

/// Expands `%USERPROFILE%` (or process environment variables such as
/// `%OneDrive%`) at the start of a Windows `REG_EXPAND_SZ` path using `home`.
#[must_use]
pub fn expand_shell_path(raw: &str, home: &Path) -> PathBuf {
    expand_shell_path_with_env(raw, home, &|var| {
        std::env::var_os(var)
            .filter(|val| !val.is_empty())
            .map(PathBuf::from)
    })
}

fn expand_shell_path_with_env(
    raw: &str,
    home: &Path,
    lookup_env: &dyn Fn(&str) -> Option<PathBuf>,
) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    if let Some(rest) = trimmed.strip_prefix('%')
        && let Some(end_idx) = rest.find('%')
        && end_idx > 0
    {
        let var_name = &rest[..end_idx];
        let suffix = rest[end_idx + 1..].trim_start_matches(['\\', '/']);
        let resolved_base = if var_name.eq_ignore_ascii_case("userprofile") {
            Some(home.to_path_buf())
        } else {
            lookup_env(var_name)
        };

        if let Some(base) = resolved_base {
            return if suffix.is_empty() {
                base
            } else {
                base.join(suffix)
            };
        }
    }

    PathBuf::from(trimmed)
}

fn expand_and_validate_shell_path(
    raw: &str,
    home: &Path,
    lookup_env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let expanded = expand_shell_path_with_env(raw, home, lookup_env);
    if is_usable_shell_path(&expanded, home) {
        Some(expanded)
    } else {
        None
    }
}

/// Rejects empty strings, unexpanded `%VAR%` placeholders, relative paths, and
/// truncated drive-less paths like `\Pictures` or `/Videos` when `home` carries
/// a Windows drive/UNC prefix.
fn is_usable_shell_path(candidate: &Path, home: &Path) -> bool {
    if candidate.as_os_str().is_empty() || has_unexpanded_env_token(candidate) {
        return false;
    }

    let home_has_drive = has_windows_drive_or_unc(home);
    if home_has_drive {
        return has_windows_drive_or_unc(candidate);
    }

    candidate.is_absolute()
}

fn has_windows_drive_or_unc(path: &Path) -> bool {
    if matches!(path.components().next(), Some(Component::Prefix(_))) {
        return true;
    }
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/'))
        || text.starts_with(r"\\")
}

fn has_unexpanded_env_token(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let mut rest = text.as_ref();
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            return false;
        };
        let token = &after[..end];
        if !token.is_empty() && !token.contains(['\\', '/', ' ']) {
            return true;
        }
        rest = &after[end + 1..];
    }
    false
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
    fn parse_discards_orphaned_onedrive_rootless_and_unexpanded_paths() {
        let corrupted_stdout = "\r\n\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n\
    {0DDD015D-B06C-45D5-8C4C-F59713854639}    REG_EXPAND_SZ    /Pictures\r\n\
    My Pictures    REG_EXPAND_SZ    \\Pictures\r\n\
    {35286A68-3C57-41A1-BBB1-0EAE73D76C95}    REG_EXPAND_SZ    \\Videos\r\n\
    My Video    REG_EXPAND_SZ    %OneDrive%\\Videos\r\n\
    Personal    REG_EXPAND_SZ    %USERPROFILE%\\Documents\r\n";

        let home = Path::new(r"C:\Users\ASUS");
        // Simulate unlinked/uninstalled OneDrive where `%OneDrive%` is absent.
        let map = parse_user_shell_folders_with_env(corrupted_stdout, home, &|_| None);

        assert!(
            !map.contains_key("Pictures"),
            "rootless /Pictures and \\Pictures must be discarded"
        );
        assert!(
            !map.contains_key("Videos"),
            "rootless \\Videos and unexpanded %OneDrive%\\Videos must be discarded"
        );
        assert_eq!(
            map.get("Documents").unwrap(),
            Path::new(r"C:\Users\ASUS\Documents")
        );
    }

    #[test]
    fn parse_expands_active_onedrive_environment_variable_when_present() {
        let onedrive_stdout = "\r\n\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders\r\n\
    {0DDD015D-B06C-45D5-8C4C-F59713854639}    REG_EXPAND_SZ    %OneDriveConsumer%\\Pictures\r\n";

        let home = Path::new(r"C:\Users\ASUS");
        let map = parse_user_shell_folders_with_env(onedrive_stdout, home, &|var| {
            if var.eq_ignore_ascii_case("OneDriveConsumer") {
                Some(PathBuf::from(r"C:\Users\ASUS\OneDrive"))
            } else {
                None
            }
        });

        assert_eq!(
            map.get("Pictures").unwrap(),
            Path::new(r"C:\Users\ASUS\OneDrive\Pictures")
        );
    }

    #[test]
    fn target_health_check_rejects_rootless_unexpanded_and_file_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let healthy = dir.path().join("Videos/Subfolder");
        assert!(check_target_directory_health(&healthy).is_ok());

        let rootless = check_target_directory_health(Path::new("Pictures")).unwrap_err();
        assert!(rootless.contains("incomplete"), "got: {rootless}");

        #[cfg(windows)]
        {
            let slash_only = check_target_directory_health(Path::new(r"\Pictures")).unwrap_err();
            assert!(slash_only.contains("incomplete"), "got: {slash_only}");
        }

        let unexpanded =
            check_target_directory_health(&dir.path().join("%OneDrive%").join("Videos"))
                .unwrap_err();
        assert!(unexpanded.contains("unexpanded"), "got: {unexpanded}");

        let file_blocker = dir.path().join("Videos");
        fs::write(&file_blocker, b"not a folder").unwrap();
        let err = check_target_directory_health(&dir.path().join("Videos")).unwrap_err();
        assert!(err.contains("exists as a file"), "got: {err}");
    }
}
