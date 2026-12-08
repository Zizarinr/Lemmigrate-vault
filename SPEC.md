# Lemmigrate — Phase 1 Technical Specification (CLI PoC)

> Updated 2026-12-08 to describe the system as built. Phase 1 is code complete;
> see [TASK.md](TASK.md) for progress, the decisions behind this design, and the
> bugs found on the way.

## 1. Objective
Build a lightweight, declarative Windows migration CLI tool in Rust
(`lemmigrate`) that captures installed apps, user folders, and basic OS settings
into a single `.lmg` (`.tar.zst`) archive, and restores them safely with dry-run
support.

## 2. Workspace Structure
```
lemmigrate/
├── Cargo.toml              # Workspace root (edition 2024)
└── crates/
    ├── core/               # Core engine — all logic lives here
    │   ├── manifest.rs     # manifest.json schema, verification, path safety
    │   ├── hasher.rs       # Streaming SHA-256
    │   ├── timestamp.rs    # RFC 3339 UTC, no date-time dependency
    │   ├── process.rs      # CommandRunner indirection over Command
    │   ├── winget.rs       # winget export/import + winget.json parsing
    │   ├── wifi.rs         # netsh wlan export/import + profile XML parsing
    │   ├── wallpaper.rs    # Registry read/write + image format sniffing
    │   ├── packager.rs     # .lmg pack/unpack
    │   ├── scanner.rs      # Hashes user folders in place
    │   ├── capture.rs      # Capture orchestration
    │   └── restore.rs      # Restore plan / apply
    └── cli/                # CLI binary (`lemmigrate.exe`)
        ├── main.rs         # Command dispatch
        ├── args.rs         # clap surface + path resolution
        └── report.rs       # Human-readable output
```

The workspace root is the project directory itself rather than a nested
`lemmigrate/` folder, to avoid a redundant level of nesting.

## 3. Core Dependencies
- `clap` (derive) — CLI argument parsing
- `serde`, `serde_json` — Manifest & config serialization
- `tar`, `zstd` — Streaming archive & fast compression (zstd level 3)
- `sha2` — SHA-256 checksum verification
- `walkdir` — Directory traversal
- `anyhow` — Error handling
- `tempfile` — Staging for generated artifacts, and restore extraction, with
  RAII cleanup

No date-time crate: `created_at` is produced by `timestamp.rs`, which converts
the Unix epoch itself (~50 lines, Howard Hinnant's `civil_from_days`).

No registry or Win32 crate: `wallpaper.rs` drives `reg` and `rundll32` through
`CommandRunner`, like every other external tool.

## 4. Archive Format (`.lmg` / `.tar.zst`)
```
backup.lmg
├── manifest.json        # Metadata, OS version, item list, SHA-256 hashes
├── apps/
│   └── winget.json      # Output of `winget export`
├── settings/
│   ├── wallpaper.<ext>  # Current desktop wallpaper (jpg | png | bmp)
│   └── wifi/            # Output of `netsh wlan export profile key=clear`
└── files/               # Selected user folders (e.g., Documents, Desktop)
```

`manifest.json` is always the **first** entry, so an archive can be described
after reading a few kilobytes rather than decompressing all of it.

Archive paths are always `/`-separated, which keeps `.lmg` readable by standard
tooling — Windows' bundled `bsdtar` opens one directly.

The wallpaper extension is taken from the source file, or sniffed from its magic
bytes when there is none: Windows stores the live wallpaper as
`%APPDATA%\...\Themes\TranscodedWallpaper`, with no extension.

## 5. Manifest Schema (`manifest.json`)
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

- `created_at` — RFC 3339, UTC, second precision.
- `source_os` — a label for humans, derived from `cmd /c ver`. Restore never
  branches on it.
- `apps_included` / `wifi_included` — whether the archive carries those
  sections, cross-checked against what actually landed on disk rather than
  against what the external tool claimed.
- `files` — every file in the archive, including the generated artifacts under
  `apps/` and `settings/`, so the whole archive can be verified and not just the
  user's documents. The manifest does not contain its own hash.
- There is deliberately **no** `wallpaper_included` flag. The wallpaper is
  detected by looking for `settings/wallpaper.{jpg,png,bmp}`, which keeps this
  schema unchanged and cannot drift from the archive's real contents.

While the schema is pre-1.0, every minor version bump is treated as breaking.

## 6. CLI Interface (MVP)

### `lemmigrate capture --out <path.lmg> [--dirs <Documents,Desktop>]`
```
--out <PATH>       Where to write the archive
--dirs <DIRS>      Comma-separated folders; relative names resolve against
                   %USERPROFILE%. Default: Documents,Desktop
--no-apps          Skip the installed app list
--no-wifi          Skip Wi-Fi profiles
--no-wallpaper     Skip the desktop wallpaper
```

1. Run `winget export -o apps/winget.json --accept-source-agreements`
2. Export Wi-Fi profiles via `netsh wlan export profile key=clear folder=...`
3. Copy the wallpaper named by `HKCU\Control Panel\Desktop\WallPaper`
4. Hash the selected user folders **in place** (SHA-256), without copying them
5. Generate `manifest.json` and stream everything into the `.lmg`

### `lemmigrate restore --in <path.lmg> [--dry-run]`
```
--in <PATH>        The archive to restore
--dry-run          Print the plan and exit, changing nothing
--to <DIR>         Destination root. Default: %USERPROFILE%
--overwrite        Replace files that already exist. Off by default
--no-apps          Do not run `winget import`
--no-wifi          Do not import Wi-Fi profiles
--no-wallpaper     Do not change the desktop wallpaper
```

1. Extract the archive to a temp dir and verify every `manifest.json` SHA-256
2. If `--dry-run`, print the planned actions (files, apps, Wi-Fi, wallpaper) and
   exit
3. Restore files (skipping existing by default), import Wi-Fi profiles, install
   the wallpaper, and run `winget import`

## 7. Phase 1 Execution Tasks
1. ~~Initialize Cargo workspace (`core` and `cli` crates).~~ **done**
2. ~~Implement `manifest` & `hasher` modules in `core`.~~ **done**
3. ~~Implement `winget` and `wifi` command wrappers (`std::process::Command`).~~ **done**
4. ~~Implement `packager` (`tar` + `zstd` pack/unpack).~~ **done**
5. ~~Wire up `capture` and `restore --dry-run` commands in `cli`.~~ **done**
6. ~~Wallpaper capture and restore (required by §4, previously unlisted here).~~ **done**

**Remaining for the v0.1 exit criterion:** a clean restore in Windows Sandbox or
a VM. It installs software and rewrites network configuration, so it cannot be
verified from a development loop.

## 8. Invariants

These hold across the implementation and should survive refactoring.

1. **User files are never staged.** `scanner` hashes them where they are and
   `packager::pack_entries` streams them from their original locations. Staging
   a copy would make a migration need twice the free disk space.
2. **`manifest.json` is the first archive entry**, enforced by the packager
   regardless of the order a caller supplies entries in.
3. **`--dry-run` is not a separate code path.** `restore::prepare` extracts and
   verifies; `apply` executes. A dry run is `prepare` without `apply`, so the
   reviewed plan is the plan that runs.
4. **No optional step may sink a migration.** A missing `winget`, an absent
   wireless adapter, no wallpaper, or a file locked by a running program each
   become a reported skip, and the manifest records what is genuinely present.
   On restore, one bad Wi-Fi profile does not stop the others.
5. **Existing files are never overwritten without `--overwrite`.** A migration
   must not clobber work already done on the new machine.
6. **A failed checksum blocks the restore entirely**, rather than restoring the
   files that happen to be intact.
7. **Archive paths can never escape the destination.** Every path is validated
   by `manifest::normalize_archive_path`, which rejects `..`, absolute paths and
   drive prefixes. An archive that attempts a traversal is rejected whole.
8. **External tools are never invoked directly.** Everything goes through
   `process::CommandRunner`, so command construction and output parsing are
   testable without a Windows host.
9. **No parsing depends on localised prose.** Wi-Fi profiles are read from the
   quoted segments `netsh` emits in every language; the wallpaper is matched on
   the `WallPaper` value name and the `REG_SZ` type marker, neither of which
   `reg` localises. *Not yet verified on a non-English Windows install.*

## 9. Security notes

- `netsh wlan export profile key=clear` writes Wi-Fi passwords **in plaintext**.
  A `.lmg` is therefore as sensitive as a password file. This is unavoidable if
  networks are to be restored without retyping them; `--no-wifi` opts out.
- The archive is not encrypted or signed in Phase 1. Integrity is covered by
  SHA-256 against tampering-by-accident, not against a motivated attacker.
