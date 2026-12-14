# Lemmigrate — Progress Log

Status as of **2026-12-08**. See [SPEC.md](SPEC.md) for the Phase 1 technical
specification and [ROADMAP.md](ROADMAP.md) for the four-phase master plan.

---

## Phase 1 — Core Engine & CLI PoC (v0.1) — COMPLETE

All initial Phase 1 execution tasks, Migration Assistant UX refinements, Rust
best-practices hardening, and the Windows Sandbox verification harness are done.

| # | Area | Status | Key Modules / Files |
|---|------|--------|---------------------|
| 1 | Cargo workspace + strict lints (`pedantic`, `perf`, `missing_docs`, no prod `unwrap`/`expect`) | done | `Cargo.toml`, `clippy.toml` |
| 2 | Typed library error hierarchy (no `anyhow` in `lemmigrate-core`) | done | `crates/core/src/error.rs` |
| 3 | Manifest, streaming SHA-256 & RFC 3339 timestamp | done | `manifest.rs`, `hasher.rs`, `timestamp.rs` |
| 4 | `winget`, `wifi` (`user=all` -> `user=current` fallback), & `wallpaper` wrappers | done | `process.rs`, `winget.rs`, `wifi.rs`, `wallpaper.rs` |
| 5 | Single-prompt UAC elevation check & relaunch (`--elevate`) | done | `elevation.rs`, `crates/cli/src/lib.rs` |
| 6 | `.lmg` streaming packager + instant O(1) `lemmigrate inspect` | done | `packager.rs`, `crates/cli/src/report.rs` |
| 7 | Migration Assistant standard folder defaults (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`) | done | `scanner.rs`, `crates/cli/src/args.rs` |
| 8 | CLI `lib.rs`/`main.rs` split, integration tests & `rustdoc` doc-tests | done | `crates/cli/tests/cli_integration.rs` |
| 9 | Automated Windows Sandbox & VM clean-restore verification harness | done | `sandbox/run-sandbox-test.ps1`, `sandbox/guest-verify.ps1` |

### Quality Gates

- **Unit, integration & doc tests:** 186 automated tests pass (`158` core unit +
  `17` CLI unit + `2` CLI integration + `9` `rustdoc` doc-tests), plus `2`
  `#[ignore]`d host smoke tests (`winget`, `wifi`).
- **Static analysis:** `cargo clippy --workspace --all-targets --locked -- -D warnings`
  passes cleanly with `clippy::pedantic`, `clippy::perf`, `missing_docs`,
  `unsafe_code = "forbid"`, `unwrap_used = "deny"`, and `expect_used = "deny"`.
- **Formatting & docs:** `cargo fmt --all -- --check` and `cargo doc --no-deps`
  pass with zero warnings.

### Final human sign-off for v0.1 tag

- Run `powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1 -Launch`
  on a machine with Windows Sandbox enabled (or run `guest-verify.ps1` inside a
  clean Windows VM) to confirm `OVERALL RESULT: PASS`.

---

## Key Architectural & UX Decisions Added in Phase 1 Completion

### 1. UAC Elevation UX modelled on macOS Migration Assistant
`winget import` prompts per package when unprivileged. Rather than silently
nagging 50 times or refusing non-admin users outright:
- `elevation::is_elevated` checks `net session` exit code (`0` = Admin, locale-free).
- `lemmigrate restore --elevate` requests UAC authorization **once up front** via
  `Start-Process -Verb RunAs -PassThru -Wait`, forwarding arguments safely with
  `--elevate` stripped.
- Running `restore` without `--elevate` prints a clear advisory notice, lets
  `winget` run normally, and automatically falls back from `user=all` to
  `user=current` during `netsh wlan add profile`.

### 2. Standard User Profile Folder Discovery
When `--dirs` is omitted, `capture` resolves all existing folders from
`DEFAULT_USER_DIRS` (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`,
`Downloads`) under `%USERPROFILE%`, skipping any default folder absent on the
host. When `--dirs` is explicitly specified, every named folder must exist so
typos still fail fast.

### 3. Instant Archive Inspection (`lemmigrate inspect`)
Because `manifest.json` is stored at entry #0 and `apps/winget.json` sorts
immediately after it (ahead of `files/`), `packager::inspect` streams only the
first few kilobytes of a `.lmg` to report OS, date, packages, Wi-Fi count,
wallpaper, and per-folder file counts — ready for Phase 2's GUI archive picker.

### 4. Typed Library Errors (`lemmigrate_core::Error`)
`anyhow` was removed from `lemmigrate-core` and kept exclusively in
`lemmigrate-cli`. `lemmigrate_core::Error` implements `std::error::Error`,
preserves full causal chains (`display_chain()`), and exposes `.root()` so Phase
2's Tauri frontend can match on semantic variants (`UnsupportedSchema`,
`VerificationFailed`, `MissingManifest`, `UnsafeArchivePath`, `NotADirectory`,
`CommandFailed`, etc.).

---

## Phase 2 — Desktop GUI MVP (v0.2) — COMPLETE

### Phase 2A — Core Wizard & Streaming Engine (`lemmigrate-core` + CLI) — COMPLETE

All `crates/core` capabilities required by the Tauri v2 Migration Assistant
wizard are implemented, serializable, and verified:

| # | Area | Status | Key Modules / Files |
|---|------|--------|---------------------|
| 1 | Real-time determinate `ProgressEvent` stream (`ProgressPhase`, `ProgressSink`) | done | `crates/core/src/progress.rs` |
| 2 | Thread-safe cooperative `CancelToken` + partial `.lmg` cleanup on cancel/error | done | `progress.rs`, `hasher.rs`, `packager.rs`, `scanner.rs`, `capture.rs`, `restore.rs` |
| 3 | Pre-capture machine discovery & metadata-only folder size estimator | done | `crates/core/src/estimate.rs`, `wifi::list_saved_profiles` |
| 4 | Full `serde` (`Serialize` / `Deserialize`) across all options, plans, reports & `ErrorInfo` | done | `error.rs`, `capture.rs`, `restore.rs`, `packager.rs`, `manifest.rs`, `scanner.rs` |
| 5 | `lemmigrate estimate` subcommand & TTY-aware `TerminalProgress` in CLI | done | `crates/cli/src/args.rs`, `report.rs`, `lib.rs` |

### Phase 2B — Desktop Wizard UI & Pre-Release Packaging (`crates/gui`) — COMPLETE

Chose **Svelte 5 + Tailwind CSS v4** over React for a lighter compiled bundle
(no virtual DOM overhead) with first-class WCAG 2.1 AA accessibility:

| # | Area | Status | Key Modules / Files |
|---|------|--------|---------------------|
| 1 | Tauri v2 backend, ACL capabilities, official brand icons (`logos/`) & locked Rust/NPM minor versions (`~2.11` / `~2.7`) | done | `crates/gui/Cargo.toml`, `tauri.conf.json`, `ui/package.json`, `icons/` |
| 2 | Thread-safe `MigrationState` (`ActiveJobGuard` RAII + `CancelToken`) & async streaming commands | done | `crates/gui/src/state.rs`, `commands.rs`, `lib.rs` |
| 3 | Modular capability catalog & frontend plugin registry (`MOD.01`..`MOD.03`, `OP.01`..`OP.02`) | done | `crates/core/src/modules.rs`, `crates/gui/ui/src/lib/modules.ts`, `components/primitives/` |
| 4 | Swiss Technical Operational UI (`SYS.MIG //`), Brand Guidelines v1.0 palette, offline `Bebas` font & `Light`/`Dark`/`Auto` theme toggle | done | `crates/gui/ui/src/app.css`, `lib/theme.ts`, `public/fonts/Bebas-Regular.ttf`, `public/logo.png` |
| 5 | Bilingual (`ID` / `EN`) WCAG-accessible 4-step Migration Assistant wizard + graceful wireless hardware detection (`wifi::is_available`) | done | `crates/core/src/wifi.rs`, `restore.rs`, `RestoreSetupStep.svelte` |
| 6 | Automated GitHub Actions CI & Windows Release pipeline (`.msi`, NSIS `.exe`, CLI `.zip`, `SHA256SUMS.txt`, auto `Pre-release` flag for `v0.x`) | done | `.github/workflows/ci.yml`, `.github/workflows/release.yml` |

---

## Phase 3 — Direct LAN / Wi-Fi Transfer (v0.3) — CODE COMPLETE

USB-free peer-to-peer Windows migration across local Wi-Fi, mobile hotspot, or Ethernet:

| # | Area | Status | Key Modules / Files |
|---|------|--------|---------------------|
| 1 | 6-digit PIN PAKE pairing (**SPAKE2** `Ed25519Group` + **HKDF-SHA256** + directional **ChaCha20-Poly1305** AEAD + 5-attempt PIN lockout) | done | `crates/core/src/network/crypto.rs` |
| 2 | Zero-config mDNS/DNS-SD discovery (`_lemmigrate._tcp.local.`) + outbound private IPv4 fallback for AP-isolated networks | done | `crates/core/src/network/discovery.rs` |
| 3 | Chunked encrypted TCP `.lmg` streaming with `.part` + `.part.meta` byte-offset auto-resume & end-to-end SHA-256 verification | done | `crates/core/src/network/transfer.rs` |
| 4 | CLI `lemmigrate send` (live capture or `--in`) & `lemmigrate receive` (auto-mDNS or `--from`, plus one-shot `--restore`) | done | `crates/cli/src/args.rs`, `lib.rs`, `report.rs`, `tests/cli_integration.rs` |
| 5 | GUI **`OP.03` Direct Wi-Fi / LAN Transfer** mode (`LanTransferStep.svelte`, 6-digit PIN console in `ProgressStep.svelte`, one-click handoff to Restore) | done | `crates/gui/src/commands.rs`, `ui/src/components/LanTransferStep.svelte`, `lib/modules.ts` |
| 6 | Instant live desktop wallpaper apply via Win32 `SystemParametersInfoW` (`SPI_SETDESKWALLPAPER`) + `WallpaperStyle`/`TileWallpaper` layout preservation | done | `crates/core/src/wallpaper.rs` |

---

## Phase 4 — Open-Source & Production Release Engineering (v1.0 Readiness) — COMPLETE

All repository governance, automated packaging, `winget-pkgs` distribution manifests, and code-signing hooks are in place:

| # | Area | Status | Key Modules / Files |
|---|------|--------|---------------------|
| 1 | Dual open-source licensing (`MIT OR Apache-2.0`) | done | `LICENSE-MIT`, `LICENSE-APACHE` |
| 2 | Contributor & Security documentation (including modular `MOD.XX` plugin authoring guide) | done | `CONTRIBUTING.md`, `SECURITY.md` |
| 3 | GitHub Issue Forms (Bug Report & New Migration Module Request) + PR quality template | done | `.github/ISSUE_TEMPLATE/*.yml`, `.github/PULL_REQUEST_TEMPLATE.md` |
| 4 | Automated GitHub Actions CI & Windows Release workflow (`.msi`, NSIS `.exe`, CLI `.zip`, `SHA256SUMS.txt`) | done | `.github/workflows/ci.yml`, `.github/workflows/release.yml` |
| 5 | `microsoft/winget-pkgs` v1.6.0 manifests (`en-US` & `id-ID`) + automated SHA-256 manifest generator | done | `packaging/winget/*.yaml`, `packaging/winget/update-manifest.ps1` |
| 6 | Windows Authenticode / SignPath.io code-signing configuration & guide | done | `crates/gui/tauri.conf.json`, `packaging/SIGNING.md` |

### Remaining External Steps for `v1.0.0` Stable Tag
1. Field-test `.lmg` & Direct LAN migration across multiple real Windows 10/11 laptops.
2. *(Optional)* Enroll `Zizarinr/Lemmigrate-vault` in [SignPath Foundation](https://about.signpath.io/product/open-source) for free open-source Authenticode signing (`packaging/SIGNING.md`).
3. Push `v1.0.0` tag and submit generated `packaging/winget/` manifests to `microsoft/winget-pkgs`.
