//! Captures and restores the desktop wallpaper (SPEC.md §4).
//!
//! Windows keeps the current wallpaper path in
//! `HKCU\Control Panel\Desktop\WallPaper` (alongside `WallpaperStyle` and
//! `TileWallpaper` layout values). Rather than link `unsafe` FFI directly in
//! Rust, this module drives `reg` and `powershell.exe` (`SystemParametersInfoW`
//! `SPI_SETDESKWALLPAPER` with `SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE`)
//! through [`crate::process::CommandRunner`] like every other external tool
//! here — keeping `unsafe_code = "forbid"` intact while applying the restored
//! wallpaper **live on screen** without a sign-out or reboot.
//!
//! One wrinkle: the registry usually points at
//! `%APPDATA%\...\Themes\TranscodedWallpaper`, which has **no file extension**.
//! The archive name is therefore chosen from the file's magic bytes so the
//! restored file is something an image viewer will open.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, ResultExt as _};
use crate::manifest;
use crate::process::CommandRunner;

/// Registry key holding the wallpaper path.
const REGISTRY_KEY: &str = r"HKCU\Control Panel\Desktop";

/// Registry value name. Not localised, so matching on it is locale-safe.
const REGISTRY_VALUE: &str = "WallPaper";

/// Additional layout registry values (Fill / Fit / Stretch / Center / Span).
const STYLE_VALUE: &str = "WallpaperStyle";
const TILE_VALUE: &str = "TileWallpaper";

/// Directory inside the archive holding settings (SPEC.md §4).
const SETTINGS_DIR: &str = "settings";

/// Stem of the archive entry; the extension is decided at capture time.
const ARCHIVE_STEM: &str = "wallpaper";

/// Optional companion metadata file storing `WallpaperStyle` and `TileWallpaper`.
const STYLE_FILE_NAME: &str = "wallpaper_style.json";

/// Extensions we are willing to produce, in magic-byte order.
const KNOWN_EXTENSIONS: [&str; 3] = ["jpg", "png", "bmp"];

/// Saved desktop fit/tile settings accompanying `settings/wallpaper.<ext>`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct WallpaperLayout {
    wallpaper_style: Option<String>,
    tile_wallpaper: Option<String>,
}

/// Reads the current wallpaper path out of the registry.
///
/// Returns `Ok(None)` when no wallpaper is set — a legitimate state, e.g. a
/// solid-colour desktop — as opposed to an error reading the registry.
///
/// # Errors
///
/// Returns an error if `reg query` cannot be launched or exits non-zero.
pub fn current_path(runner: &dyn CommandRunner) -> Result<Option<PathBuf>> {
    let output = runner
        .run(
            "reg",
            &[
                OsString::from("query"),
                OsString::from(REGISTRY_KEY),
                OsString::from("/v"),
                OsString::from(REGISTRY_VALUE),
            ],
        )
        .context("failed to read the wallpaper setting from the registry")?;

    output.ensure_success()?;

    Ok(parse_registry_value(&output.stdout))
}

/// Copies the current wallpaper into `staging`, returning its archive path.
///
/// `Ok(None)` means there was nothing to capture.
///
/// # Errors
///
/// Returns an error if reading the registry fails, if the wallpaper path
/// recorded in the registry no longer exists, or if copying into `staging` fails.
pub fn export(runner: &dyn CommandRunner, staging: &Path) -> Result<Option<String>> {
    run_export(runner, staging).context("failed to capture the desktop wallpaper")
}

fn run_export(runner: &dyn CommandRunner, staging: &Path) -> Result<Option<String>> {
    let Some(source) = current_path(runner)? else {
        return Ok(None);
    };

    if !source.is_file() {
        // The registry can name a wallpaper that has since been deleted.
        return Err(Error::MissingFile {
            message: "the wallpaper no longer exists at".to_string(),
            path: source,
        });
    }

    let archive_path = format!(
        "{SETTINGS_DIR}/{ARCHIVE_STEM}.{}",
        archive_extension(&source)?
    );
    let destination = manifest::resolve_under(staging, &archive_path);

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create `{}`", parent.display()))?;
    }

    fs::copy(&source, &destination)
        .with_context(|| format!("failed to copy `{}` into the archive", source.display()))?;

    // Best-effort capture of Fill/Fit/Center/Span layout (`WallpaperStyle` &
    // `TileWallpaper`) so the restored image appears with identical framing.
    let layout = WallpaperLayout {
        wallpaper_style: query_optional_reg_sz(runner, STYLE_VALUE),
        tile_wallpaper: query_optional_reg_sz(runner, TILE_VALUE),
    };
    if (layout.wallpaper_style.is_some() || layout.tile_wallpaper.is_some())
        && let Some(parent) = destination.parent()
        && let Ok(bytes) = serde_json::to_vec_pretty(&layout)
    {
        let _ = fs::write(parent.join(STYLE_FILE_NAME), bytes);
    }

    Ok(Some(archive_path))
}

/// Finds the wallpaper inside an extracted archive, whatever its extension.
#[must_use]
pub fn find_in(staging: &Path) -> Option<PathBuf> {
    let settings = staging.join(SETTINGS_DIR);

    KNOWN_EXTENSIONS
        .iter()
        .map(|extension| settings.join(format!("{ARCHIVE_STEM}.{extension}")))
        .find(|candidate| candidate.is_file())
}

/// Installs `source` at `destination` and makes it the desktop wallpaper.
///
/// `destination` must be somewhere permanent: Windows reads the file from that
/// path on every sign-in, so pointing the registry at a temp directory would
/// leave the user with a blank desktop later.
///
/// # Errors
///
/// Returns [`Error::MissingFile`] if `source` is missing, or an error if copying
/// the image or updating `HKCU\Control Panel\Desktop\WallPaper` fails.
pub fn import(runner: &dyn CommandRunner, source: &Path, destination: &Path) -> Result<()> {
    run_import(runner, source, destination).with_context(|| {
        format!(
            "failed to restore the desktop wallpaper to `{}`",
            destination.display()
        )
    })
}

fn run_import(runner: &dyn CommandRunner, source: &Path, destination: &Path) -> Result<()> {
    if !source.is_file() {
        return Err(Error::MissingFile {
            message: "no wallpaper to restore at".to_string(),
            path: source.to_path_buf(),
        });
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create `{}`", parent.display()))?;
    }
    fs::copy(source, destination).with_context(|| {
        format!(
            "failed to copy the wallpaper to `{}`",
            destination.display()
        )
    })?;

    // Restore saved Fill/Fit/Tile layout before triggering the live desktop repaint.
    if let Some(source_dir) = source.parent()
        && let Ok(raw) = fs::read(source_dir.join(STYLE_FILE_NAME))
        && let Ok(layout) = serde_json::from_slice::<WallpaperLayout>(&raw)
    {
        if let Some(style) = layout.wallpaper_style.as_deref() {
            let _ = write_reg_sz(runner, STYLE_VALUE, OsString::from(style));
        }
        if let Some(tile) = layout.tile_wallpaper.as_deref() {
            let _ = write_reg_sz(runner, TILE_VALUE, OsString::from(tile));
        }
    }

    let mut value = OsString::from("");
    value.push(destination);
    write_reg_sz(runner, REGISTRY_VALUE, value)?;

    // Invoke Win32 `SystemParametersInfoW(SPI_SETDESKWALLPAPER = 0x0014, 0, path,
    // SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE = 0x03)` so Windows 10/11
    // immediately regenerates `TranscodedWallpaper` and repaints the live desktop
    // without requiring a sign-out (unlike `rundll32 UpdatePerUserSystemParameters`,
    // which modern Explorer ignores). Best-effort: the registry is already updated.
    let _ = runner.run(
        "powershell.exe",
        &[
            OsString::from("-NoProfile"),
            OsString::from("-NonInteractive"),
            OsString::from("-ExecutionPolicy"),
            OsString::from("Bypass"),
            OsString::from("-Command"),
            OsString::from(build_live_wallpaper_script(destination)),
        ],
    );

    Ok(())
}

fn query_optional_reg_sz(runner: &dyn CommandRunner, value_name: &str) -> Option<String> {
    let out = runner
        .run(
            "reg",
            &[
                OsString::from("query"),
                OsString::from(REGISTRY_KEY),
                OsString::from("/v"),
                OsString::from(value_name),
            ],
        )
        .ok()?;
    if !out.success() {
        return None;
    }
    parse_named_reg_sz(&out.stdout, value_name)
}

fn write_reg_sz(runner: &dyn CommandRunner, value_name: &str, data: OsString) -> Result<()> {
    runner
        .run(
            "reg",
            &[
                OsString::from("add"),
                OsString::from(REGISTRY_KEY),
                OsString::from("/v"),
                OsString::from(value_name),
                OsString::from("/t"),
                OsString::from("REG_SZ"),
                OsString::from("/d"),
                data,
                OsString::from("/f"),
            ],
        )?
        .ensure_success()?;
    Ok(())
}

/// Builds the PowerShell P/Invoke snippet calling `user32.dll!SystemParametersInfoW`
/// with `SPI_SETDESKWALLPAPER (0x0014)` and `SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE (0x03)`.
fn build_live_wallpaper_script(destination: &Path) -> String {
    let escaped = destination.to_string_lossy().replace('\'', "''");
    format!(
        "Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; \
         public static class LmgDesk {{ \
         [DllImport(\"user32.dll\", CharSet = CharSet.Unicode, SetLastError = true)] \
         public static extern bool SystemParametersInfo(uint uiAction, uint uiParam, string pvParam, uint fWinIni); \
         }}'; \
         if (-not [LmgDesk]::SystemParametersInfo(0x0014, 0, '{escaped}', 0x03)) {{ exit 1 }}"
    )
}

/// Reads the `WallPaper` value out of `reg query` output.
///
/// Returns `None` for an unset (empty) wallpaper. Only the value name and the
/// `REG_SZ` type marker are matched, neither of which `reg` localises.
#[must_use]
pub fn parse_registry_value(stdout: &str) -> Option<PathBuf> {
    parse_named_reg_sz(stdout, REGISTRY_VALUE).map(PathBuf::from)
}

fn parse_named_reg_sz(stdout: &str, expected_name: &str) -> Option<String> {
    for line in stdout.lines() {
        // Skip the blank lines and the key header `reg` prints around the value.
        let Some((name, value)) = line.split_once("REG_SZ") else {
            continue;
        };

        if !name.trim().eq_ignore_ascii_case(expected_name) {
            continue;
        }

        let value = value.trim();
        return (!value.is_empty()).then(|| value.to_string());
    }

    None
}

/// Picks the archive extension for a wallpaper file.
///
/// Prefers the source's own extension, and otherwise sniffs the magic bytes —
/// `TranscodedWallpaper` has no extension but is a JPEG in practice.
fn archive_extension(source: &Path) -> Result<&'static str> {
    if let Some(extension) = source.extension().and_then(|ext| ext.to_str()) {
        if let Some(known) = KNOWN_EXTENSIONS
            .iter()
            .find(|known| extension.eq_ignore_ascii_case(known))
        {
            return Ok(known);
        }
        // `.jpeg`, `.jfif` and friends: normalise rather than invent a new one.
        if extension.eq_ignore_ascii_case("jpeg") || extension.eq_ignore_ascii_case("jfif") {
            return Ok("jpg");
        }
    }

    let header = read_header(source)?;
    Ok(sniff_extension(&header))
}

/// Reads just enough of a file to identify it.
fn read_header(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;

    let mut header = vec![0u8; 8];
    let mut file =
        fs::File::open(path).with_context(|| format!("failed to open `{}`", path.display()))?;

    // A short read is fine; `sniff_extension` falls back for anything it does
    // not recognise.
    let read = file
        .read(&mut header)
        .with_context(|| format!("failed to read `{}`", path.display()))?;
    header.truncate(read);

    Ok(header)
}

fn sniff_extension(header: &[u8]) -> &'static str {
    match header {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'B', b'M', ..] => "bmp",
        // Matches JPEG (`[0xFF, 0xD8, 0xFF, ..]`) as well as unknown headers:
        // Windows writes `TranscodedWallpaper` as a JPEG, so defaulting to
        // `jpg` beats dropping the wallpaper entirely.
        _ => "jpg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::process::testing::FakeRunner;

    /// Shape of a real `reg query` response.
    const REG_OUTPUT: &str = "\r\nHKEY_CURRENT_USER\\Control Panel\\Desktop\r\n    \
         WallPaper    REG_SZ    C:\\Users\\ziaza\\Pictures\\wallpaper.jpg\r\n\r\n";

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0x4A, 0x46];
    const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    const BMP: &[u8] = &[0x42, 0x4D, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00];

    fn chain(error: &Error) -> String {
        error.display_chain()
    }

    #[test]
    fn reads_the_wallpaper_path_from_the_registry() {
        let runner = FakeRunner::new().ok(REG_OUTPUT);

        assert_eq!(
            current_path(&runner).unwrap(),
            Some(PathBuf::from("C:\\Users\\ziaza\\Pictures\\wallpaper.jpg"))
        );
        assert_eq!(
            runner.command_lines(),
            vec!["reg query HKCU\\Control Panel\\Desktop /v WallPaper"]
        );
    }

    #[test]
    fn an_unset_wallpaper_is_not_an_error() {
        let runner = FakeRunner::new()
            .ok("\r\nHKEY_CURRENT_USER\\Control Panel\\Desktop\r\n    WallPaper    REG_SZ    \r\n");

        assert_eq!(current_path(&runner).unwrap(), None);
    }

    #[test]
    fn surfaces_a_registry_read_failure() {
        let runner = FakeRunner::new().fail(1, "ERROR: The system was unable to find the key.");

        let error = chain(&current_path(&runner).unwrap_err());

        assert!(error.contains("unable to find"), "unexpected: {error}");
    }

    #[test]
    fn parses_the_value_line_only() {
        assert_eq!(
            parse_registry_value(REG_OUTPUT),
            Some(PathBuf::from("C:\\Users\\ziaza\\Pictures\\wallpaper.jpg"))
        );
        assert_eq!(parse_registry_value(""), None);
        assert_eq!(
            parse_registry_value("HKEY_CURRENT_USER\\Control Panel"),
            None
        );
    }

    #[test]
    fn keeps_paths_containing_spaces_intact() {
        let output = "    WallPaper    REG_SZ    C:\\Users\\ziaza\\My Pictures\\foto saya.png\r\n";

        assert_eq!(
            parse_registry_value(output),
            Some(PathBuf::from(
                "C:\\Users\\ziaza\\My Pictures\\foto saya.png"
            ))
        );
    }

    #[test]
    fn exports_a_wallpaper_into_the_documented_archive_path() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("bagus.png");
        fs::write(&source, PNG).unwrap();

        let staging = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().ok(&format!(
            "    WallPaper    REG_SZ    {}\r\n",
            source.display()
        ));

        let archive_path = export(&runner, staging.path()).unwrap();

        assert_eq!(archive_path.as_deref(), Some("settings/wallpaper.png"));
        assert_eq!(
            fs::read(staging.path().join("settings").join("wallpaper.png")).unwrap(),
            PNG
        );
    }

    #[test]
    fn names_an_extensionless_transcoded_wallpaper_from_its_magic_bytes() {
        let dir = tempfile::tempdir().unwrap();
        // Exactly what Windows writes: no extension, JPEG content.
        let source = dir.path().join("TranscodedWallpaper");
        fs::write(&source, JPEG).unwrap();

        let staging = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().ok(&format!(
            "    WallPaper    REG_SZ    {}\r\n",
            source.display()
        ));

        assert_eq!(
            export(&runner, staging.path()).unwrap().as_deref(),
            Some("settings/wallpaper.jpg")
        );
    }

    #[test]
    fn exporting_without_a_wallpaper_yields_nothing() {
        let staging = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().ok("    WallPaper    REG_SZ    \r\n");

        assert_eq!(export(&runner, staging.path()).unwrap(), None);
    }

    #[test]
    fn exporting_a_deleted_wallpaper_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new().ok(&format!(
            "    WallPaper    REG_SZ    {}\r\n",
            dir.path().join("hilang.jpg").display()
        ));

        let err = export(&runner, staging.path()).unwrap_err();
        assert!(matches!(err.root(), Error::MissingFile { .. }));

        let error = chain(&err);
        assert!(error.contains("no longer exists"), "unexpected: {error}");
    }

    #[test]
    fn finds_a_wallpaper_of_any_known_extension() {
        for (extension, bytes) in [("jpg", JPEG), ("png", PNG), ("bmp", BMP)] {
            let staging = tempfile::tempdir().unwrap();
            let settings = staging.path().join("settings");
            fs::create_dir_all(&settings).unwrap();
            fs::write(settings.join(format!("wallpaper.{extension}")), bytes).unwrap();

            assert_eq!(
                find_in(staging.path()),
                Some(settings.join(format!("wallpaper.{extension}"))),
                "failed for .{extension}"
            );
        }
    }

    #[test]
    fn finds_nothing_in_an_archive_without_a_wallpaper() {
        let staging = tempfile::tempdir().unwrap();

        assert_eq!(find_in(staging.path()), None);
    }

    #[test]
    fn import_installs_the_file_then_points_the_registry_at_it() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wallpaper.jpg");
        fs::write(&source, JPEG).unwrap();

        let destination = dir.path().join("Pictures").join("wallpaper.jpg");
        let runner = FakeRunner::new().ok("").ok("");

        import(&runner, &source, &destination).unwrap();

        // The file must land before the registry points at it, or Windows
        // would briefly reference a path that does not exist.
        assert_eq!(fs::read(&destination).unwrap(), JPEG);
        let calls = runner.command_lines();
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[0],
            format!(
                "reg add HKCU\\Control Panel\\Desktop /v WallPaper /t REG_SZ /d {} /f",
                destination.display()
            )
        );
        assert!(calls[1].starts_with("powershell.exe -NoProfile -NonInteractive"));
        assert!(calls[1].contains("SystemParametersInfo(0x0014, 0,"));
        assert!(calls[1].contains(&destination.display().to_string()));
    }

    #[test]
    fn export_and_import_preserve_wallpaper_style_and_tile_layout() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wide.jpg");
        fs::write(&source, JPEG).unwrap();

        let staging = tempfile::tempdir().unwrap();
        let export_runner = FakeRunner::new()
            .ok(&format!(
                "    WallPaper    REG_SZ    {}\r\n",
                source.display()
            ))
            .ok("    WallpaperStyle    REG_SZ    6\r\n")
            .ok("    TileWallpaper    REG_SZ    0\r\n");

        let archive_rel = export(&export_runner, staging.path()).unwrap().unwrap();
        assert!(
            staging
                .path()
                .join("settings/wallpaper_style.json")
                .is_file()
        );

        let dest = dir.path().join("Pictures/Lemmigrate/wallpaper.jpg");
        let import_runner = FakeRunner::new().ok("").ok("").ok("").ok("");
        import(&import_runner, &staging.path().join(archive_rel), &dest).unwrap();

        let lines = import_runner.command_lines();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("/v WallpaperStyle /t REG_SZ /d 6"));
        assert!(lines[1].contains("/v TileWallpaper /t REG_SZ /d 0"));
        assert!(lines[2].contains("/v WallPaper /t REG_SZ"));
        assert!(lines[3].contains("SystemParametersInfo(0x0014"));
    }

    #[test]
    fn import_refuses_a_missing_source_without_touching_the_registry() {
        let dir = tempfile::tempdir().unwrap();
        let runner = FakeRunner::new();

        let err = import(
            &runner,
            &dir.path().join("absent.jpg"),
            &dir.path().join("out.jpg"),
        )
        .unwrap_err();
        assert!(matches!(err.root(), Error::MissingFile { .. }));

        let error = chain(&err);
        assert!(
            error.contains("no wallpaper to restore"),
            "unexpected: {error}"
        );
        assert!(runner.calls().is_empty(), "the registry must be untouched");
    }

    #[test]
    fn import_surfaces_a_registry_write_failure() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wallpaper.jpg");
        fs::write(&source, JPEG).unwrap();

        let runner = FakeRunner::new().fail(1, "ERROR: Access is denied.");
        let error = chain(&import(&runner, &source, &dir.path().join("out.jpg")).unwrap_err());

        assert!(error.contains("Access is denied"), "unexpected: {error}");
    }

    #[test]
    fn a_failing_refresh_does_not_fail_the_import() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wallpaper.jpg");
        fs::write(&source, JPEG).unwrap();
        let destination = dir.path().join("out.jpg");

        // `reg add` succeeds, the rundll32 refresh does not.
        let runner = FakeRunner::new().ok("").fail(1, "rundll32 failed");

        // The setting is already persisted, so this must still succeed.
        import(&runner, &source, &destination).unwrap();
        assert!(destination.is_file());
    }

    #[test]
    fn sniffs_known_image_formats() {
        assert_eq!(sniff_extension(JPEG), "jpg");
        assert_eq!(sniff_extension(PNG), "png");
        assert_eq!(sniff_extension(BMP), "bmp");

        // Unrecognised and truncated input falls back to jpg.
        assert_eq!(sniff_extension(b"not an image"), "jpg");
        assert_eq!(sniff_extension(&[]), "jpg");
        assert_eq!(sniff_extension(&[0xFF]), "jpg");
    }

    #[test]
    fn normalises_jpeg_spellings_and_trusts_known_extensions() {
        let dir = tempfile::tempdir().unwrap();

        // Extension wins when it is one we know, without reading the file.
        let png = dir.path().join("a.PNG");
        fs::write(&png, PNG).unwrap();
        assert_eq!(archive_extension(&png).unwrap(), "png");

        for name in ["b.jpeg", "c.JFIF"] {
            let path = dir.path().join(name);
            fs::write(&path, JPEG).unwrap();
            assert_eq!(
                archive_extension(&path).unwrap(),
                "jpg",
                "failed for {name}"
            );
        }

        // An unknown extension falls back to the magic bytes.
        let odd = dir.path().join("d.theme");
        fs::write(&odd, BMP).unwrap();
        assert_eq!(archive_extension(&odd).unwrap(), "bmp");
    }
}
