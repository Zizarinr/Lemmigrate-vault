# Lemmigrate

A **Migration Assistant for Windows**: capture your installed apps, Wi-Fi
profiles, desktop wallpaper, and standard user folders into a single `.lmg`
archive, inspect it instantaneously, and restore it onto a new laptop — with a
verified dry run and optional single-prompt UAC elevation.

Written in Rust. No runtime, no installer, one executable.

> **Status: v0.3 development (CLI + Desktop GUI + Direct LAN/Wi-Fi Transfer).**
> Both the CLI (`lemmigrate`) and the accessible Tauri v2 + Svelte 5 Migration
> Assistant desktop wizard (`lemmigrate-gui`) support `.lmg` file migration and
> USB-free direct PC-to-PC transfer over local Wi-Fi/Ethernet (mDNS + 6-digit
> SPAKE2 PIN + ChaCha20-Poly1305 + byte-offset auto-resume). Run the automated
> [Windows Sandbox verification harness](sandbox/README.md) to validate
> clean-machine restores. Treat `.lmg` archives as a migration convenience,
> **not** as your only backup.

---

## What it migrates

| Category | Captured via | Restored via |
|---|---|---|
| **Installed apps** | `winget export` | `winget import` |
| **Wi-Fi profiles** | `netsh wlan export profile key=clear` | `netsh wlan add profile` (`user=all`, falling back to `user=current`) |
| **Desktop wallpaper** | `HKCU\Control Panel\Desktop` (`WallPaper`, `WallpaperStyle`, `TileWallpaper`) | registry + Win32 `SystemParametersInfoW` (`SPI_SETDESKWALLPAPER`) live apply |
| **User folders** | streamed straight from disk (default: `Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`) | copied to the destination |

Everything lands in one `.lmg` file with a leading `manifest.json` recording a
SHA-256 digest for every entry, so restore refuses to touch a corrupted archive.

## What it does *not* do

- Move installed programs themselves. It records *which* apps you had and asks
  `winget` to reinstall them. Apps outside the `winget` catalogue, and their
  licences and app-specific settings, are not covered.
- Migrate browser profiles, Outlook `.pst`/`.ost` state, saved Windows
  credentials, or the registry beyond the desktop wallpaper.
- Work across user accounts or Active Directory domains. Capture and restore
  assume one user profile.
- Run on anything other than Windows.

---

## Requirements

- Windows 10 or 11
- [`winget`](https://aka.ms/getwinget) (App Installer) — optional; without it
  the app list is skipped rather than failing
- Rust 1.85+ to build from source

## Build

### CLI (`lemmigrate.exe`)

```powershell
cargo build -p lemmigrate-cli --release
```

The CLI binary lands at `target\release\lemmigrate.exe`.

### Desktop GUI Wizard (`lemmigrate-gui.exe`)

Requires Node.js 20+ and the Microsoft Edge WebView2 runtime (preinstalled on Windows 11):

```powershell
cd crates\gui\ui
npm install

# Development window with hot reload:
npm run tauri:dev

# Or preview UI in a standard browser with simulated data:
npm run dev

# Production installer (.msi / NSIS .exe) & release binary:
npm run tauri:build
```

> If `cargo` is not on your `PATH`, prefix it:
> `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`

### Publishing a GitHub Pre-Release / Release

Pushing any `v*` tag triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) on `windows-latest`, which runs the full workspace test suite, builds the Tauri `.msi` and NSIS `-setup.exe` installers plus the portable `lemmigrate.exe` CLI archive, generates `SHA256SUMS.txt`, and publishes a GitHub Release (automatically marked **Pre-release** for `v0.x.y` and `-alpha`/`-beta`/`-rc` tags):

```powershell
git tag v0.2.0-beta.1
git push origin v0.2.0-beta.1
```

## Test & Quality Gates

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

Two smoke tests are `#[ignore]`d because they touch the real machine. Run them
deliberately:

```powershell
# Checks our parser still matches the real winget export schema.
cargo test -p lemmigrate-core -- --ignored winget

# WARNING: writes your Wi-Fi passwords in plaintext to a temp directory.
cargo test -p lemmigrate-core -- --ignored wifi
```

To run the clean-machine restore verification in **Windows Sandbox**:

```powershell
powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1 -Launch
```

See [sandbox/README.md](sandbox/README.md) for VM instructions if Windows
Sandbox is not enabled on your edition of Windows.

---

## Usage

### 0. Size your machine first — `estimate`

```powershell
lemmigrate estimate
```

Scans filesystem metadata without hashing file contents and reports available
categories (`winget`, saved Wi-Fi networks without exporting keys, desktop
wallpaper) plus per-folder sizes across the 6 standard user folders — powering
both CLI pre-flight checks and the Migration Assistant checklist UI.

### 1. On the old laptop — capture

```powershell
lemmigrate capture --out D:\backup.lmg
```

When `--dirs` is omitted, Lemmigrate automatically captures every existing
standard user folder under `%USERPROFILE%` (`Documents`, `Desktop`, `Pictures`,
`Music`, `Videos`, `Downloads`), matching the user-account scope of macOS
Migration Assistant. Pass `--dirs Documents,Desktop` (or absolute paths) to
choose specific folders.

```
Captured from Windows 11 (build 26200)
  apps    50 packages
  wi-fi   3 profiles
  paper   settings/wallpaper.png
  files   1842 files, 4.1 GiB

Wrote D:\backup.lmg (2.7 GiB from 4.1 GiB)
Compressed to 66% of the original size.
```

Files locked by a running program are reported and skipped, never fatal:

```
3 file(s) could not be read:
  C:\Users\you\Documents\Outlook Files\archive.ost — The process cannot access the file...
```

### 2. Instant preview — inspect without extracting

```powershell
lemmigrate inspect --in D:\backup.lmg
```

Reads only the leading metadata headers (`manifest.json` and `apps/winget.json`)
without decompressing user files:

```
Archive D:\backup.lmg (2.7 GiB)
  source OS  Windows 11 (build 26200)
  created    2026-12-08T05:38:47Z
  schema     0.1.0

Categories
  apps       50 package(s)
    Git.Git
    Mozilla.Firefox
    ... and 48 more
  wi-fi      3 profile(s)
  wallpaper  settings/wallpaper.png

User folders (1842 file(s) total)
  Desktop      14 file(s)
  Documents    920 file(s)
  Downloads    68 file(s)
  Pictures     840 file(s)
```

### 3. On the new laptop — look before you leap (`--dry-run`)

```powershell
lemmigrate restore --in D:\backup.lmg --dry-run
```

A dry run extracts the archive to a temp directory and re-hashes every file
against `manifest.json`, confirming the archive survived the trip without
changing anything on the target machine.

### 4. Restore for real (with single-prompt UAC elevation)

```powershell
lemmigrate restore --in D:\backup.lmg --elevate
```

Passing `--elevate` requests Administrator authorization **once up front** via
Windows UAC (just like macOS Migration Assistant), preventing per-installer UAC
popups during `winget import`. If you run without `--elevate` in a standard
terminal, Lemmigrate prints an advisory note, lets `winget` prompt as needed,
and automatically falls back from `user=all` to `user=current` when importing
Wi-Fi profiles.

### 5. Direct PC-to-PC Transfer over Wi-Fi / LAN (No USB Drive)

When both laptops are connected to the same Wi-Fi, mobile hotspot, or Ethernet
switch, stream directly without creating an external backup file first:

```powershell
# On the old laptop (captures on the fly, announces via mDNS, and prints a 6-digit PIN):
lemmigrate send

# On the new laptop (auto-discovers the sender via mDNS, pairs via SPAKE2, and restores):
lemmigrate receive --pin 482-910 --restore --elevate
```

If campus or office Wi-Fi blocks mDNS multicast (AP isolation), pass the direct
IP address shown on the sender screen (`--from 192.168.1.24:53120`). Interrupted
transfers resume automatically from `.part` byte offsets.

### CLI Summary

```
estimate [--dirs <DIRS>]
capture  --out <PATH> [--dirs <DIRS>] [--no-apps] [--no-wifi] [--no-wallpaper]
inspect  --in <PATH>
restore  --in <PATH> [--dry-run] [--to <DIR>] [--overwrite] [--elevate]
                      [--no-apps] [--no-wifi] [--no-wallpaper]
send     [--in <PATH>] [--pin <PIN>] [--port <PORT>] [--no-mdns]
         [--dirs <DIRS>] [--no-apps] [--no-wifi] [--no-wallpaper]
receive  --pin <PIN> [--from <IP:PORT>] [--out <PATH>] [--restore] [--dry-run]
         [--to <DIR>] [--overwrite] [--elevate] [--no-apps] [--no-wifi] [--no-wallpaper]
```

`lemmigrate <command> --help` prints the full option details.

---

## Safety

- **Existing files are never overwritten by default.** Restore skips files that
  already exist on the new machine unless `--overwrite` is explicitly passed.
- **A corrupted archive is refused outright.** Every extracted file is re-hashed
  against `manifest.json` before anything is written to the destination.
- **Archive paths cannot escape the destination.** Every entry is validated; an
  archive attempting `..` or an absolute/drive-prefixed path is rejected whole.
- **Your Wi-Fi passwords are in the archive in plaintext.** That is how
  `netsh wlan export key=clear` works, and it is required to restore networks
  without retyping keys. Treat a `.lmg` like a password file, or pass
  `--no-wifi` to omit wireless profiles.

---

## Archive format

A `.lmg` is a standard zstd-compressed tarball (`.tar.zst`). Windows' bundled
`tar` opens it directly:

```powershell
tar -tf backup.lmg          # list
tar -xf backup.lmg -C .\out # extract
```

```
backup.lmg
├── manifest.json            metadata + SHA-256 of every entry (always first)
├── apps/
│   └── winget.json          output of `winget export`
├── files/                   captured user folders
│   ├── Documents/...
│   ├── Desktop/...
│   └── Pictures/...
└── settings/
    ├── wallpaper.png        current desktop wallpaper
    └── wifi/*.xml           output of `netsh wlan export profile`
```

---

## Project layout

```
crates/core/   engine: typed Error, manifest, hashing, winget, wifi, wallpaper,
               elevation, estimate, progress, packaging, capture and restore
crates/cli/    the `lemmigrate` CLI library + binary: argument parsing and reports
crates/gui/    the `lemmigrate-gui` desktop wizard (Tauri v2 + Svelte 5 + Tailwind v4)
sandbox/       automated Windows Sandbox (.wsb) & VM clean-restore test harness
```

All migration logic lives in `crates/core`, which exposes a structured `Error`
enum (no `anyhow` in the library crate) and routes every external command
through `CommandRunner`. Strict workspace lints (`missing_docs`,
`unsafe_code = "forbid"`, `clippy::pedantic`, `clippy::perf`, and denying
`unwrap`/`expect` in production code) guard the crate boundary for Phase 2's GUI.

## Roadmap

- **v0.1** — Core engine, CLI (`estimate`, `capture`, `inspect`, `restore`), Sandbox harness *(done)*
- **v0.2** — Accessible desktop GUI wizard (Tauri v2 + Svelte 5 + Tailwind CSS, Swiss Operational UI, ID/EN) *(done)*
- **v0.3** — Direct laptop-to-laptop transfer over LAN (mDNS + 6-digit SPAKE2 PIN + ChaCha20-Poly1305 + auto-resume) *(current)*
- **v1.0** — Code-signed installer (SignPath), `winget-pkgs` distribution, open-source community docs

See [ROADMAP.md](ROADMAP.md), [SPEC.md](SPEC.md), and [TASK.md](TASK.md).

## License

MIT OR Apache-2.0
