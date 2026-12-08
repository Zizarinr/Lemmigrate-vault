# LemmeGrate

Move a Windows machine to a new one: capture your installed apps, Wi-Fi
profiles, wallpaper and chosen folders into a single `.lmg` archive, then
restore it on the new laptop — with a dry run that shows exactly what will
happen before anything changes.

Written in Rust. No runtime, no installer, one executable.

> **Status: pre-release (v0.1 development).** Phase 1 is code complete and
> tested, but it has **not yet been validated by a clean restore in a fresh
> Windows VM**, which is the release criterion. Treat `.lmg` archives as a
> convenience, **not** as your only backup.

---

## What it migrates

| | Captured via | Restored via |
|---|---|---|
| **Installed apps** | `winget export` | `winget import` |
| **Wi-Fi profiles** | `netsh wlan export profile key=clear` | `netsh wlan add profile` |
| **Desktop wallpaper** | `HKCU\Control Panel\Desktop` | registry + `rundll32` refresh |
| **User folders** | streamed straight from disk | copied to the destination |

Everything lands in one `.lmg` file with a `manifest.json` recording a SHA-256
for every entry, so restore can refuse to touch a corrupted archive.

## What it does *not* do

- Move installed programs themselves. It records *which* apps you had and asks
  `winget` to reinstall them. Apps outside the winget catalogue, and their
  licences and settings, are not covered.
- Migrate browser profiles, Outlook data, saved credentials, or the registry
  beyond the wallpaper.
- Work across user accounts or domains. Capture and restore assume one user
  profile.
- Run on anything but Windows.

---

## Requirements

- Windows 10 or 11
- [`winget`](https://aka.ms/getwinget) (App Installer) — optional; without it
  the app list is skipped rather than failing
- Rust 1.85+ to build from source

## Build

```powershell
cargo build --release
```

The binary lands at `target\release\lemmigrate.exe`.

> If `cargo` is not on your `PATH`, prefix it:
> `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`

## Test

```powershell
cargo test --workspace
```

Two smoke tests are `#[ignore]`d because they touch the real machine. Run them
deliberately:

```powershell
# Checks our parser still matches the real winget export schema.
cargo test -p lemmigrate-core -- --ignored winget

# WARNING: writes your Wi-Fi passwords in plaintext to a temp directory.
cargo test -p lemmigrate-core -- --ignored wifi
```

---

## Usage

### On the old laptop

```powershell
lemmigrate capture --out D:\backup.lmg --dirs Documents,Desktop
```

```
Captured from Windows 11 (build 26200)
  apps    50 packages
  wi-fi   3 profiles
  paper   settings/wallpaper.png
  files   1842 files, 4.1 GiB

Wrote D:\backup.lmg (2.7 GiB from 4.1 GiB)
Compressed to 66% of the original size.
```

Folder names in `--dirs` are relative to `%USERPROFILE%`, so `Documents` means
`C:\Users\you\Documents`. Absolute paths work too. The default is
`Documents,Desktop`.

Files locked by a running program are reported and skipped, not fatal:

```
3 file(s) could not be read:
  C:\Users\you\Documents\Outlook Files\archive.ost — The process cannot access the file...
```

### On the new laptop — look before you leap

```powershell
lemmigrate restore --in D:\backup.lmg --dry-run
```

```
DRY RUN — nothing on this machine will be changed.

Archive captured from Windows 11 (build 26200)
  created 2026-12-08T05:38:47Z
  checksums   all 1846 file(s) verified

Files into C:\Users\you
  1842 to write, 0 already present
  create    C:\Users\you\Documents\catatan.txt
  ... and 1841 more

Apps to install: 50
  Git.Git
  Mozilla.Firefox
  ... and 48 more

Wi-Fi profiles to import: 3
  HomeNetwork
  ...

Wallpaper to install at C:\Users\you\Pictures\LemmeGrate\wallpaper.png
```

A dry run extracts the archive to a temp directory and re-hashes every file, so
it tells you whether the archive survived the trip. It writes nothing to your
machine.

Then, for real:

```powershell
lemmigrate restore --in D:\backup.lmg
```

### Flags

```
capture --out <PATH> [--dirs <DIRS>] [--no-apps] [--no-wifi] [--no-wallpaper]
restore --in <PATH> [--dry-run] [--to <DIR>] [--overwrite]
                    [--no-apps] [--no-wifi] [--no-wallpaper]
```

`lemmigrate <command> --help` prints the full list.

---

## Safety

**Existing files are never overwritten by default.** If the new laptop already
has `Documents\notes.txt`, restore leaves it alone and says so. Pass
`--overwrite` only when you mean it.

**A corrupted archive is refused outright.** Every file is re-hashed against the
manifest before anything is written. A truncated copy, a bad USB stick, or a
file that is not a `.lmg` all fail with a clear error and change nothing.

**Archive paths cannot escape the destination.** Every entry is validated, and
an archive attempting `..` or an absolute path is rejected entirely rather than
partially extracted.

**Your Wi-Fi passwords are in the archive in plaintext.** That is how
`netsh wlan export key=clear` works, and it is the only way to restore the
networks without retyping them. A `.lmg` is as sensitive as a password file —
do not email it or leave it on a shared drive. Use `--no-wifi` to leave them
out.

---

## Archive format

A `.lmg` is a zstd-compressed tarball — nothing proprietary. If LemmeGrate ever
fails you, Windows' own bundled `tar` opens it:

```powershell
tar -tf backup.lmg          # list
tar -xf backup.lmg -C .\out # extract
```

```
backup.lmg
├── manifest.json            metadata + SHA-256 of every entry (always first)
├── apps/
│   └── winget.json          output of `winget export`
├── settings/
│   ├── wallpaper.png        current desktop wallpaper
│   └── wifi/*.xml           output of `netsh wlan export profile`
└── files/                   the folders you selected
    ├── Documents/...
    └── Desktop/...
```

`manifest.json` is stored first so tools can describe an archive after reading a
few kilobytes instead of decompressing all of it.

```json
{
  "schema_version": "0.1.0",
  "created_at": "2026-12-08T10:00:00Z",
  "source_os": "Windows 11 (build 26200)",
  "apps_included": true,
  "wifi_included": true,
  "files": [
    { "relative_path": "files/Documents/notes.txt", "sha256": "..." }
  ]
}
```

---

## Project layout

```
crates/core/   engine: manifest, hashing, winget, wifi, wallpaper,
               packaging, capture and restore orchestration
crates/cli/    the `lemmigrate` binary: argument parsing and output
```

All the logic lives in `crates/core`, which never calls
`std::process::Command` directly — external tools go through a `CommandRunner`
trait. That keeps command construction and output parsing unit-testable without
a Windows host, and lets the planned GUI drive the same code paths as the CLI.

## Roadmap

- **v0.1** — CLI proof of concept *(current)*
- **v0.2** — desktop GUI wizard (Tauri v2 + React)
- **v0.3** — direct laptop-to-laptop transfer over LAN, no flash drive
- **v1.0** — signed installer, CI, winget distribution

See [ROADMAP.md](ROADMAP.md) for detail, [SPEC.md](SPEC.md) for the Phase 1
specification, and [TASK.md](TASK.md) for progress and the design decisions
behind the current code.

## License

MIT OR Apache-2.0
