# Lemmigrate — Phase 1 Technical Specification (CLI & Core Engine)

> Updated 2026-12-08 to reflect the completed Phase 1 implementation, Migration
> Assistant UX alignment, typed library error model, and Windows Sandbox harness.
> See [TASK.md](TASK.md) for the full decision and verification log.

## 1. Objective
Build a lightweight, declarative Windows migration tool in Rust (`lemmigrate`)
modelled on macOS Migration Assistant: capture installed apps, standard user
profile folders, Wi-Fi networks, and desktop wallpaper into a single `.lmg`
(`.tar.zst`) archive, inspect it instantaneously, and restore it safely with
verified dry-run and single-prompt UAC elevation support.

## 2. Workspace Structure
```
.
├── Cargo.toml              # Workspace root (edition 2024) + strict [workspace.lints]
├── clippy.toml             # Denies unwrap/expect in production, allows in tests
├── crates/
│   ├── core/               # Core library (`lemmigrate_core`) — zero `anyhow`
│   │   ├── error.rs        # Typed `Error` enum + serializable `ErrorInfo`
│   │   ├── progress.rs     # `ProgressEvent`, `ProgressSink`, `CancelToken`
│   │   ├── estimate.rs     # Pre-capture machine discovery & metadata sizing
│   │   ├── manifest.rs     # manifest.json schema, verification, path safety
│   │   ├── hasher.rs       # Streaming 64 KiB SHA-256
│   │   ├── timestamp.rs    # RFC 3339 UTC, Howard Hinnant `civil_from_days`
│   │   ├── process.rs      # `CommandRunner` trait, `SystemRunner`, `FakeRunner`
│   │   ├── elevation.rs    # Admin token detection (`net session`) & UAC relaunch
│   │   ├── winget.rs       # `winget export`/`import` + JSON parsing
│   │   ├── wifi.rs         # `netsh wlan` export/import (`user=all` -> `user=current`)
│   │   ├── wallpaper.rs    # Registry read/write + magic-byte format sniffing
│   │   ├── packager.rs     # `.lmg` pack/unpack + O(1) header `inspect`
│   │   ├── scanner.rs      # In-place folder hashing + `DEFAULT_USER_DIRS`
│   │   ├── capture.rs      # Capture orchestration + `Selection`
│   │   └── restore.rs      # Restore prepare/apply + `OverwritePolicy`
│   └── cli/                # CLI library + binary (`lemmigrate.exe`)
│       ├── src/lib.rs      # Command execution & UAC elevation flow
│       ├── src/main.rs     # Thin binary entry point
│       ├── src/args.rs     # `clap` surface + profile folder discovery
│       ├── src/report.rs   # Formatted reports (`capture`, `inspect`, `restore`)
│       └── tests/          # End-to-end CLI integration tests
└── sandbox/                # Automated Windows Sandbox (.wsb) & VM test harness
```

## 3. Core Dependencies & Workspace Lints
- **Library (`lemmigrate-core`)**: `serde`, `serde_json`, `tar`, `zstd` (level 3),
  `sha2`, `walkdir`, `tempfile`. **No `anyhow`** — library errors use a concrete
  `lemmigrate_core::Error` enum so structured frontends (Phase 2 Tauri GUI) can
  match failure modes without string parsing.
- **Binary (`lemmigrate-cli`)**: `clap` (derive), `anyhow`, `lemmigrate-core`.
- **No date-time or Win32 FFI crates**: `timestamp.rs` formats Unix epoch
  timestamps directly; OS tools (`winget`, `netsh`, `reg`, `rundll32`, `net`,
  `powershell.exe`) are driven exclusively via `CommandRunner`.
- **Workspace Lints**: `unsafe_code = "forbid"`, `missing_docs = "deny"`,
  `clippy::all = "deny"`, `clippy::pedantic = "deny"`, `clippy::perf = "deny"`,
  `clippy::unwrap_used = "deny"`, `clippy::expect_used = "deny"` (with test
  exemptions in `clippy.toml`).

## 4. Archive Format (`.lmg` / `.tar.zst`)
```
backup.lmg
├── manifest.json        # Entry #0: metadata, OS version, file list, SHA-256 hashes
├── apps/
│   └── winget.json      # Entry #1 (when present): output of `winget export`
├── files/               # Selected user folders (Documents, Desktop, Pictures, ...)
└── settings/
    ├── wallpaper.<ext>  # Current desktop wallpaper (jpg | png | bmp)
    └── wifi/*.xml       # Output of `netsh wlan export profile key=clear`
```

Because entries are sorted alphabetically immediately after `manifest.json`,
`apps/winget.json` precedes `files/`. `packager::inspect` reads both metadata
files in milliseconds and stops before the `files/` payload begins.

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

## 6. CLI Interface

### `lemmigrate estimate [--dirs <DIRS>]`
- Sizes candidate user folders via filesystem metadata (`stat`, no SHA-256 read)
  and probes `winget`, saved Wi-Fi profile names (`netsh wlan show profiles`, no
  plaintext keys exported), and current desktop wallpaper size.

### `lemmigrate capture --out <path.lmg> [--dirs <DIRS>]`
- `--out <PATH>`: Destination archive (`.lmg` appended when no extension given).
- `--dirs <DIRS>`: Optional comma-separated folder list (relative to
  `%USERPROFILE%` or absolute). When omitted, Lemmigrate discovers all existing
  standard profile folders: `Documents`, `Desktop`, `Pictures`, `Music`,
  `Videos`, `Downloads`.
- `--no-apps`, `--no-wifi`, `--no-wallpaper`: Opt out of optional categories.

### `lemmigrate inspect --in <path.lmg>`
- Streams only the leading archive metadata headers and prints source OS,
  timestamp, schema, package count/preview, Wi-Fi profile count, wallpaper entry,
  and per-folder file counts without extracting payload files.

### `lemmigrate restore --in <path.lmg> [FLAGS]`
- `--in <PATH>`: Archive to restore.
- `--dry-run`: Extract to temp dir, verify all SHA-256 digests, print plan, and exit.
- `--to <DIR>`: Destination root (defaults to `%USERPROFILE%`).
- `--overwrite`: Replace existing files (off by default).
- `--elevate`: If not already elevated, request Administrator privileges once up
  front via Windows UAC (`Start-Process -Verb RunAs -Wait`) before restoring.
- `--no-apps`, `--no-wifi`, `--no-wallpaper`: Skip optional categories on restore.

## 7. Invariants

1. **User files are never staged during capture.** `scanner` hashes in place and
   `packager::pack_entries` streams from source paths.
2. **`manifest.json` is always the first archive entry.**
3. **`--dry-run` shares the exact preparation pipeline (`restore::prepare`).**
4. **No optional step may sink a migration.** Missing tools, locked files, or
   absent hardware degrade to `StepStatus::Skipped` with a clear reason. On
   restore, `wifi::import_profile` tries `user=all` and automatically falls back
   to `user=current` when non-elevated.
5. **Existing files are never overwritten without `OverwritePolicy::Overwrite`.**
6. **Any failed SHA-256 checksum blocks `PreparedRestore::apply` completely.**
7. **Archive paths cannot escape the destination** (`normalize_archive_path`).
8. **External tools are never invoked directly** (`process::CommandRunner`).
9. **No parsing depends on localised prose** (`net session` exit status for
   elevation, quoted segments for `netsh`, `WallPaper`/`REG_SZ` tokens for `reg`).
