//! Wrapper around `netsh wlan` for Wi-Fi profiles (SPEC.md §6).
//!
//! Capture runs `netsh wlan export profile key=clear`, which drops one XML file
//! per saved network (including its plaintext key). Restore feeds each file back
//! through `netsh wlan add profile`, preferring machine-wide `user=all` and
//! falling back to per-user `user=current` when running without Administrator
//! privileges on a policy-restricted system.
//!
//! `netsh` output is localised, so nothing here matches on English prose: the
//! profile name and file are read out of the quoted segments that `netsh` emits
//! in every language, and profile names are otherwise taken from the XML itself.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result, ResultExt as _};
use crate::process::{CommandOutput, CommandRunner};

/// The executable we drive.
const PROGRAM: &str = "netsh";

/// Where Wi-Fi profiles land inside a `.lmg` archive (SPEC.md §4).
pub const ARCHIVE_DIR: &str = "settings/wifi";

/// A Wi-Fi profile and the XML file holding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Network name as stored in the profile.
    pub name: String,
    /// Path of the profile XML.
    pub path: PathBuf,
}

/// Returns `true` if Windows reports at least one wireless network interface
/// via `netsh wlan show interfaces` (and `wlansvc` is running).
///
/// `netsh` prints localised labels, so rather than matching English prose this
/// checks for a canonical `8-4-4-4-12` hexadecimal interface `GUID` on any
/// `" : "` row — emitted in every Windows locale whenever a WLAN adapter is
/// present (even while disconnected or radio-off), and absent on Ethernet-only
/// desktop PCs or when `wlansvc` is stopped.
#[must_use]
pub fn is_available(runner: &dyn CommandRunner) -> bool {
    runner
        .run(
            PROGRAM,
            &[
                OsString::from("wlan"),
                OsString::from("show"),
                OsString::from("interfaces"),
            ],
        )
        .ok()
        .filter(CommandOutput::success)
        .is_some_and(|output| has_interface_guid(&output.stdout))
}

/// Scans `netsh wlan show interfaces` stdout for at least one interface GUID.
#[must_use]
fn has_interface_guid(stdout: &str) -> bool {
    stdout.lines().any(|line| {
        line.split_once(" : ")
            .is_some_and(|(_label, value)| is_guid(value.trim()))
    })
}

/// Checks whether `value` has the canonical 36-byte `8-4-4-4-12` hex UUID shape.
#[must_use]
fn is_guid(value: &str) -> bool {
    if value.len() != 36 {
        return false;
    }
    value.bytes().enumerate().all(|(idx, byte)| match idx {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

/// Runs `netsh wlan show profiles` to list saved network names without
/// exporting plaintext keys to disk.
///
/// Used by pre-capture discovery (`estimate`) so a wizard UI can show how many
/// wireless networks exist before the user starts a capture.
///
/// # Errors
///
/// Returns an error if `netsh` cannot be launched or exits non-zero (for
/// example on a desktop PC with no wireless adapter).
pub fn list_saved_profiles(runner: &dyn CommandRunner) -> Result<Vec<String>> {
    let output = runner
        .run(
            PROGRAM,
            &[
                OsString::from("wlan"),
                OsString::from("show"),
                OsString::from("profiles"),
            ],
        )
        .context("failed to query saved Wi-Fi profiles")?;

    output.ensure_success()?;
    Ok(parse_show_profiles_output(&output.stdout))
}

/// Parses profile names from `netsh wlan show profiles` output across locales.
///
/// `netsh` prints section headers ending with `:` (empty value) and profile
/// rows formatted as `    <localised scope label> : <profile name>`. Matching
/// on the `" : "` delimiter with a non-empty right-hand value avoids depending
/// on English prose.
#[must_use]
pub fn parse_show_profiles_output(stdout: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in stdout.lines() {
        let Some((_label, raw_name)) = line.split_once(" : ") else {
            continue;
        };
        let name = raw_name.trim();
        if !name.is_empty() && !names.iter().any(|existing| existing == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// Runs `netsh wlan export profile key=clear folder=<folder>`.
///
/// Returns the profiles `netsh` reported writing — empty when the machine has
/// no saved networks. Callers should treat an `Err` as "skip Wi-Fi" rather than
/// aborting a capture: a desktop with no wireless adapter fails here.
///
/// # Errors
///
/// Returns an error if `folder` cannot be created or if `netsh` fails to launch
/// or exits with a non-zero status.
pub fn export_all(runner: &dyn CommandRunner, folder: &Path) -> Result<Vec<Profile>> {
    run_export_all(runner, folder).context("failed to export Wi-Fi profiles")
}

fn run_export_all(runner: &dyn CommandRunner, folder: &Path) -> Result<Vec<Profile>> {
    fs::create_dir_all(folder)
        .with_context(|| format!("failed to create `{}`", folder.display()))?;

    let mut folder_arg = OsString::from("folder=");
    folder_arg.push(folder);

    let output = runner.run(
        PROGRAM,
        &[
            OsString::from("wlan"),
            OsString::from("export"),
            OsString::from("profile"),
            OsString::from("key=clear"),
            folder_arg,
        ],
    )?;

    output.ensure_success()?;

    Ok(parse_export_output(&output.stdout, folder))
}

/// Imports a Wi-Fi profile XML via `netsh wlan add profile`.
///
/// Attempts `user=all` first so the network is available across the machine. If
/// `netsh` rejects `user=all` (for instance, when running non-elevated under a
/// policy that restricts all-user WLAN profiles), retries once with
/// `user=current` before reporting failure.
///
/// # Errors
///
/// Returns [`Error::MissingFile`] if `path` does not exist, or an error if both
/// `user=all` and `user=current` profile imports fail.
pub fn import_profile(runner: &dyn CommandRunner, path: &Path) -> Result<()> {
    run_import_profile(runner, path)
        .with_context(|| format!("failed to import Wi-Fi profile `{}`", path.display()))
}

fn run_import_profile(runner: &dyn CommandRunner, path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(Error::MissingFile {
            message: "no Wi-Fi profile to import at".to_string(),
            path: path.to_path_buf(),
        });
    }

    let add_with_scope = |scope: &str| {
        let mut filename_arg = OsString::from("filename=");
        filename_arg.push(path);

        runner.run(
            PROGRAM,
            &[
                OsString::from("wlan"),
                OsString::from("add"),
                OsString::from("profile"),
                filename_arg,
                OsString::from(scope),
            ],
        )
    };

    let all_users = add_with_scope("user=all")?;
    if all_users.success() {
        return Ok(());
    }

    // Fallback for non-elevated sessions where all-user WLAN profiles are blocked.
    let current_user = add_with_scope("user=current")?;
    if current_user.success() {
        return Ok(());
    }

    all_users.ensure_success()?;
    Ok(())
}

/// Reads the profile name and file out of `netsh wlan export` output.
///
/// `netsh` prints one line per profile, e.g.
/// `Interface profile "HomeNetwork" is saved in file ".\Wi-Fi-HomeNetwork.xml"`.
/// Only the two quoted segments are used, so the parse holds on non-English
/// Windows. The reported file name is re-anchored to `folder` because `netsh`
/// echoes it relative to the working directory.
#[must_use]
pub fn parse_export_output(stdout: &str, folder: &Path) -> Vec<Profile> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut quoted = quoted_segments(line);
            let name = quoted.next()?.trim();
            let file = quoted.next()?;

            if name.is_empty() {
                return None;
            }

            Some(Profile {
                name: name.to_string(),
                path: folder.join(Path::new(file).file_name()?),
            })
        })
        .collect()
}

/// Lists the profile XML files in a directory in deterministic path order.
///
/// Used by `restore --dry-run` to report which networks would be imported.
/// Files that do not parse fall back to their file stem rather than being
/// dropped, so nothing silently disappears from the plan.
///
/// # Errors
///
/// Returns an I/O error if `dir` exists as a directory that cannot be read.
pub fn profiles_in(dir: &Path) -> Result<Vec<Profile>> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut profiles = Vec::new();

    for entry in fs::read_dir(dir).with_context(|| format!("failed to read `{}`", dir.display()))? {
        let path = entry
            .with_context(|| format!("failed to read an entry in `{}`", dir.display()))?
            .path();

        let is_xml = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"));
        if !is_xml || !path.is_file() {
            continue;
        }

        let name = fs::read_to_string(&path)
            .ok()
            .and_then(|xml| profile_name(&xml))
            .or_else(|| {
                path.file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
            })
            .unwrap_or_default();

        profiles.push(Profile { name, path });
    }

    // `read_dir` order is platform-defined; sort so plans are reproducible.
    profiles.sort_by(|a, b| a.path.cmp(&b.path));

    Ok(profiles)
}

/// Extracts the network name from a WLAN profile XML.
///
/// The profile name is the first `<name>` element, before the `<SSIDConfig>`
/// block repeats it. A deliberately minimal scan — SPEC.md §3 pulls in no XML
/// parser, and the input is a file `netsh` wrote moments earlier.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::wifi::profile_name;
///
/// let xml = "<WLANProfile><name>Kantor &amp; Lab</name></WLANProfile>";
/// assert_eq!(profile_name(xml).as_deref(), Some("Kantor & Lab"));
/// ```
#[must_use]
pub fn profile_name(xml: &str) -> Option<String> {
    const OPEN: &str = "<name>";
    const CLOSE: &str = "</name>";

    let start = xml.find(OPEN)? + OPEN.len();
    let end = start + xml[start..].find(CLOSE)?;

    let name = unescape_xml(xml[start..end].trim());
    (!name.is_empty()).then_some(name)
}

/// Yields the `"..."`-delimited segments of a line, in order.
fn quoted_segments(line: &str) -> impl Iterator<Item = &str> {
    line.split('"').skip(1).step_by(2)
}

/// The five XML predefined entities.
const ENTITIES: [(&str, char); 5] = [
    ("&amp;", '&'),
    ("&lt;", '<'),
    ("&gt;", '>'),
    ("&quot;", '"'),
    ("&apos;", '\''),
];

fn unescape_xml(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;

    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        rest = &rest[index..];

        if let Some((entity, replacement)) =
            ENTITIES.iter().find(|(entity, _)| rest.starts_with(entity))
        {
            out.push(*replacement);
            rest = &rest[entity.len()..];
        } else {
            // Not an entity we know: keep the bare `&` and move past it.
            out.push('&');
            rest = &rest[1..];
        }
    }

    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::process::testing::FakeRunner;

    /// Renders the whole context chain, the way the CLI reports it.
    fn chain(error: &Error) -> String {
        error.display_chain()
    }

    /// Shape of a real `netsh wlan export profile key=clear` run.
    const EXPORT_OUTPUT: &str = "\r\n\
        Interface profile \"HomeNetwork\" is saved in file \".\\Wi-Fi-HomeNetwork.xml\" \r\n\
        Interface profile \"Kantor 5GHz\" is saved in file \".\\Wi-Fi-Kantor 5GHz.xml\" \r\n";

    fn profile_xml(name: &str) -> String {
        format!(
            r#"<?xml version="1.0"?>
<WLANProfile xmlns="http://www.microsoft.com/networking/WLAN/profile/v1">
	<name>{name}</name>
	<SSIDConfig>
		<SSID>
			<hex>486F6D654E6574776F726B</hex>
			<name>{name}</name>
		</SSID>
	</SSIDConfig>
	<connectionType>ESS</connectionType>
</WLANProfile>"#
        )
    }

    #[test]
    fn export_builds_the_documented_command_line() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("settings").join("wifi");
        let runner = FakeRunner::new().ok(EXPORT_OUTPUT);

        let profiles = export_all(&runner, &folder).unwrap();

        assert_eq!(
            runner.command_lines(),
            vec![format!(
                "netsh wlan export profile key=clear folder={}",
                folder.display()
            )]
        );
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].name, "HomeNetwork");
        assert_eq!(profiles[0].path, folder.join("Wi-Fi-HomeNetwork.xml"));
        assert_eq!(profiles[1].name, "Kantor 5GHz");
        assert_eq!(profiles[1].path, folder.join("Wi-Fi-Kantor 5GHz.xml"));
    }

    #[test]
    fn export_creates_the_target_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("settings").join("wifi");

        export_all(&FakeRunner::new().ok(""), &folder).unwrap();

        assert!(folder.is_dir());
    }

    #[test]
    fn export_reports_no_profiles_on_a_machine_without_any() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().ok("\r\nThere are no wireless profiles configured.\r\n");

        assert_eq!(export_all(&runner, dir.path()).unwrap(), [] as [Profile; 0]);
    }

    #[test]
    fn export_surfaces_a_netsh_failure() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().fail(1, "There is no wireless interface on the system.");

        let error = chain(&export_all(&runner, dir.path()).unwrap_err());

        assert!(
            error.contains("failed to export Wi-Fi profiles"),
            "unexpected: {error}"
        );
        assert!(
            error.contains("no wireless interface"),
            "unexpected: {error}"
        );
    }

    #[test]
    fn import_builds_the_documented_command_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Wi-Fi-HomeNetwork.xml");
        fs::write(&path, profile_xml("HomeNetwork")).unwrap();

        let runner = FakeRunner::new().ok("");
        import_profile(&runner, &path).unwrap();

        assert_eq!(
            runner.command_lines(),
            vec![format!(
                "netsh wlan add profile filename={} user=all",
                path.display()
            )]
        );
    }

    #[test]
    fn import_falls_back_to_current_user_when_all_users_is_denied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Wi-Fi-HomeNetwork.xml");
        fs::write(&path, profile_xml("HomeNetwork")).unwrap();

        // `user=all` fails (e.g. non-admin under restricted policy), `user=current` succeeds.
        let runner = FakeRunner::new().fail(1, "Access is denied.").ok("");
        import_profile(&runner, &path).unwrap();

        assert_eq!(
            runner.command_lines(),
            vec![
                format!(
                    "netsh wlan add profile filename={} user=all",
                    path.display()
                ),
                format!(
                    "netsh wlan add profile filename={} user=current",
                    path.display()
                ),
            ]
        );
    }

    #[test]
    fn import_refuses_a_missing_file_without_running_netsh() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new();

        let err = import_profile(&runner, &dir.path().join("absent.xml")).unwrap_err();
        assert!(matches!(err.root(), Error::MissingFile { .. }));

        let error = chain(&err);
        assert!(
            error.contains("no Wi-Fi profile to import"),
            "unexpected: {error}"
        );
        assert!(
            runner.calls().is_empty(),
            "netsh should not have been called"
        );
    }

    #[test]
    fn import_surfaces_a_netsh_failure_when_both_scopes_fail() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.xml");
        fs::write(&path, "not a profile").unwrap();

        let runner = FakeRunner::new()
            .fail(1, "The profile is not valid.")
            .fail(1, "The profile is not valid.");
        let error = chain(&import_profile(&runner, &path).unwrap_err());

        // Which profile failed matters as much as why, when restoring many.
        assert!(error.contains("broken.xml"), "unexpected error: {error}");
        assert!(error.contains("not valid"), "unexpected error: {error}");
    }

    #[test]
    fn parses_only_lines_with_two_quoted_segments() {
        let folder = Path::new("settings/wifi");
        let stdout = "Profiles on interface Wi-Fi:\r\n\
            Interface profile \"HomeNetwork\" is saved in file \".\\Wi-Fi-HomeNetwork.xml\"\r\n\
            Interface profile \"Partial\" with no file\r\n";

        let profiles = parse_export_output(stdout, folder);

        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "HomeNetwork");
    }

    #[test]
    fn re_anchors_netsh_paths_onto_the_requested_folder() {
        let folder = Path::new("C:\\staging\\settings\\wifi");
        let stdout = "Interface profile \"Home\" is saved in file \".\\Wi-Fi-Home.xml\"";

        assert_eq!(
            parse_export_output(stdout, folder)[0].path,
            folder.join("Wi-Fi-Home.xml")
        );
    }

    #[test]
    fn reads_the_profile_name_from_xml() {
        assert_eq!(
            profile_name(&profile_xml("HomeNetwork")).as_deref(),
            Some("HomeNetwork")
        );
    }

    #[test]
    fn unescapes_entities_in_profile_names() {
        assert_eq!(
            profile_name(&profile_xml("Tom &amp; Jerry&apos;s &lt;WiFi&gt;")).as_deref(),
            Some("Tom & Jerry's <WiFi>")
        );
        // A double-escaped ampersand must not be unescaped twice.
        assert_eq!(
            profile_name(&profile_xml("A&amp;amp;B")).as_deref(),
            Some("A&amp;B")
        );
        // A stray ampersand is kept as-is rather than swallowed.
        assert_eq!(
            profile_name(&profile_xml("A & B")).as_deref(),
            Some("A & B")
        );
    }

    #[test]
    fn rejects_xml_without_a_usable_name() {
        assert_eq!(profile_name("<WLANProfile></WLANProfile>"), None);
        assert_eq!(profile_name("<name>unterminated"), None);
        assert_eq!(profile_name(&profile_xml("   ")), None);
        assert_eq!(profile_name(""), None);
    }

    #[test]
    fn lists_profiles_in_a_directory_in_a_stable_order() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("b.xml"), profile_xml("Office")).unwrap();
        fs::write(dir.path().join("a.XML"), profile_xml("HomeNetwork")).unwrap();
        fs::write(dir.path().join("notes.txt"), "ignored").unwrap();

        let profiles = profiles_in(dir.path()).unwrap();

        assert_eq!(profiles.len(), 2, "only .xml files count: {profiles:?}");
        assert_eq!(profiles[0].name, "HomeNetwork");
        assert_eq!(profiles[1].name, "Office");
    }

    #[test]
    fn falls_back_to_the_file_stem_for_unparsable_profiles() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Wi-Fi-Mystery.xml"), "<WLANProfile/>").unwrap();

        let profiles = profiles_in(dir.path()).unwrap();

        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Wi-Fi-Mystery");
    }

    /// Exercises the real `netsh` on the host, to confirm the export output is
    /// still shaped the way [`parse_export_output`] expects.
    ///
    /// Ignored by default, and not only because it needs a wireless adapter:
    /// `key=clear` writes your Wi-Fi passwords in plaintext into a temp
    /// directory. Run it deliberately, with
    /// `cargo test -p lemmigrate-core -- --ignored wifi`.
    #[test]
    #[ignore = "requires a wireless adapter; exports plaintext Wi-Fi keys"]
    fn smoke_test_against_the_real_netsh() {
        let dir = tempfile::tempdir().unwrap();
        let profiles = export_all(&crate::process::SystemRunner, dir.path()).unwrap();

        // Every profile netsh claimed to write must actually be on disk and
        // re-readable, which is what capture relies on.
        for profile in &profiles {
            assert!(profile.path.is_file(), "netsh did not write {profile:?}");
            assert!(!profile.name.is_empty(), "unnamed profile: {profile:?}");
        }

        assert_eq!(
            profiles.len(),
            profiles_in(dir.path()).unwrap().len(),
            "stdout parse and directory scan disagree"
        );
    }

    #[test]
    fn listing_a_missing_directory_yields_nothing() {
        let dir = tempfile::tempdir().unwrap();

        assert_eq!(
            profiles_in(&dir.path().join("absent")).unwrap(),
            [] as [Profile; 0]
        );
    }

    #[test]
    fn parses_saved_profile_names_from_netsh_show_profiles_across_locales() {
        let stdout = "\r\n\
            Profiles on interface Wi-Fi:\r\n\
            \r\n\
            Group policy profiles (read only)\r\n\
            ---------------------------------\r\n\
                <None>\r\n\
            \r\n\
            User profiles\r\n\
            -------------\r\n\
                All User Profile     : HomeNetwork\r\n\
                Profil Pengguna      : Kantor : 5GHz\r\n";

        let runner = FakeRunner::new().ok(stdout);
        let names = list_saved_profiles(&runner).unwrap();

        assert_eq!(names, vec!["HomeNetwork", "Kantor : 5GHz"]);
        assert_eq!(runner.command_lines(), vec!["netsh wlan show profiles"]);
    }

    #[test]
    fn is_available_detects_wireless_interface_guid_even_when_disconnected() {
        let stdout = "\r\n\
            There is 1 interface on the system:\r\n\
            \r\n\
                Name                   : Wi-Fi\r\n\
                Description            : Intel(R) Wi-Fi 6 AX203\r\n\
                GUID                   : 4961bc89-298f-4834-85bd-c5f9f4fbdf9c\r\n\
                State                  : disconnected\r\n";

        let runner = FakeRunner::new().ok(stdout);
        assert!(is_available(&runner));
        assert_eq!(runner.command_lines(), vec!["netsh wlan show interfaces"]);
    }

    #[test]
    fn is_available_returns_false_on_desktop_without_wireless_hardware_or_service() {
        let no_hw = FakeRunner::new().ok("There is no wireless interface on the system.\r\n");
        assert!(!is_available(&no_hw));

        let stopped = FakeRunner::new().fail(
            1,
            "The Wireless AutoConfig Service (wlansvc) is not running.",
        );
        assert!(!is_available(&stopped));
    }
}
