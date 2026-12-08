# LemmeGrate — Phase 1 Technical Specification (CLI PoC)

## 1. Objective
Build a lightweight, declarative Windows migration CLI tool in Rust (`lemmigrate`) that captures installed apps, user folders, and basic OS settings into a single `.lmg` (`.tar.zst`) archive, and restores them safely with dry-run support.

## 2. Workspace Structure
lemmigrate/
├── Cargo.toml           # Workspace root
└── crates/
    ├── core/            # Core engine (scanner, packager, manifest, executor)
    └── cli/             # CLI binary (`lemmigrate.exe`)

## 3. Core Dependencies
- `clap` (derive) — CLI argument parsing
- `serde`, `serde_json` — Manifest & config serialization
- `tar`, `zstd` — Streaming archive & fast compression
- `sha2` — SHA-256 checksum verification
- `walkdir` — Directory traversal
- `anyhow` — Error handling

## 4. Archive Format (`.lmg` / `.tar.zst`)
backup.lmg
├── manifest.json        # Metadata, OS version, item list, SHA-256 hashes
├── apps/
│   └── winget.json      # Output of `winget export`
├── settings/
│   ├── wallpaper.<ext>  # Current desktop wallpaper
│   └── wifi/            # Output of `netsh wlan export profile key=clear`
└── files/               # Selected user folders (e.g., Documents, Desktop)

## 5. Manifest Schema (`manifest.json`)
{
  "schema_version": "0.1.0",
  "created_at": "2026-12-08T10:00:00Z",
  "source_os": "Windows 11",
  "apps_included": true,
  "wifi_included": true,
  "files": [
    { "relative_path": "files/Documents/notes.txt", "sha256": "..." }
  ]
}

## 6. CLI Interface (MVP)
- `lemmigrate capture --out <path.lmg> --dirs <Documents,Desktop>`
  1. Run `winget export -o apps/winget.json --accept-source-agreements`
  2. Export Wi-Fi profiles via `netsh wlan export profile`
  3. Copy selected user folders & compute SHA-256 hashes
  4. Generate `manifest.json` and compress all into `.lmg`

- `lemmigrate restore --in <path.lmg> [--dry-run]`
  1. Extract archive to temp dir & verify `manifest.json` SHA-256 hashes
  2. If `--dry-run`, print planned actions (apps to install, files to copy) and exit
  3. Restore files (skip existing by default), import Wi-Fi profiles, and run `winget import`

## 7. Phase 1 Execution Tasks
1. Initialize Cargo workspace (`core` and `cli` crates).
2. Implement `manifest` & `hasher` modules in `core`.
3. Implement `winget` and `wifi` command wrappers (`std::process::Command`).
4. Implement `packager` (`tar` + `zstd` pack/unpack).
5. Wire up `capture` and `restore --dry-run` commands in `cli`.