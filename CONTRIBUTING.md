# Contributing to Lemmigrate

Thank you for helping build an open-source, accessible **Migration Assistant for Windows**!

---

## Development Setup

### Prerequisites
- **Windows 10 or Windows 11**
- **Rust 1.85+** (`rustup` with `rustfmt` and `clippy`)
- **Node.js 20+** and `npm` (for the Tauri v2 + Svelte 5 desktop UI)
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11)

### Running Locally

```powershell
# 1. Run all Rust unit, integration, and doc tests
cargo test --workspace

# 2. Launch the Desktop Wizard in development mode (with hot reload)
cd crates\gui\ui
npm install
npm run tauri:dev

# 3. Or preview the Svelte UI in a standard web browser with simulated data
npm run dev
```

---

## Architectural Guardrails

Lemmigrate enforces strict boundaries across its three workspace crates:

1. **`crates/core` (`lemmigrate-core`)** — Pure migration engine:
   - **No `anyhow`** in the library crate; expose typed variants on `lemmigrate_core::Error` (`error.rs`).
   - **`unsafe_code = "forbid"`**, **`unwrap_used = "deny"`**, and **`expect_used = "deny"`** in production code (`clippy.toml` permits `unwrap`/`expect` inside `#[cfg(test)]`).
   - **Never invoke external OS processes directly** (`winget`, `netsh`, `reg`, `powershell.exe`). Route every external command through `process::CommandRunner` so unit tests remain fast, deterministic, and side-effect-free via `FakeRunner`.
   - **Never stage user files to a temp directory during capture.** Hash in place (`scanner.rs`) and stream straight into the `.lmg` zstd tarball (`packager.rs`).
   - **Document every public item** (`missing_docs = "deny"`, including `# Errors` sections on fallible functions).

2. **`crates/cli` (`lemmigrate-cli`)** — Terminal UX:
   - Splits `src/lib.rs` and `src/main.rs` so end-to-end flows are integration-tested in `crates/cli/tests/cli_integration.rs`.

3. **`crates/gui` (`lemmigrate-gui`)** — Tauri v2 + Svelte 5 + Tailwind CSS v4 Desktop Wizard:
   - **Accessibility First (WCAG 2.1 AA)**:
     - Maintain semantic landmarks, `<fieldset>`/`<legend>` or ARIA equivalents, programmatic `headingEl?.focus()` on step transitions, `role="progressbar"`, and `>= 44px` (`min-h-11`) primary hit targets.
     - Verify contrast across both **Light** (`Technical White #F7F9F6`) and **Dark** (`#0E1821` / `Swiss Deep Navy #1A2D3C`) themes.
     - Keep all UI strings bilingual (**Indonesian `id`** and **English `en`**) in `crates/gui/ui/src/lib/i18n.ts`.

---

## How to Add a New Migration Module (`MOD.XX`)

Both the Rust engine and the Svelte UI use a **modular capability registry** so adding a new system migration feature (for example, *VS Code Extensions*, *Windows Terminal `settings.json`*, or *PowerShell `$PROFILE`*) does not require rewriting wizard screens:

1. **Core Wrapper (`crates/core/src/<module>.rs`)**:
   - Implement `export` and `import` (driving external tools via `&dyn CommandRunner`) plus unit tests with `FakeRunner`.
   - Degrade gracefully to `StepStatus::Skipped(reason)` when optional software/hardware is absent on either the source or target PC.
2. **Core Module Catalog (`crates/core/src/modules.rs`)**:
   - Add the new variant to `ModuleId`, `Selection`, and `REGISTERED_MODULES` (`code: "MOD.04"`, `archive_prefix`, `requires_admin_on_restore`, `contains_sensitive_data`).
3. **Capture, Estimate & Restore (`capture.rs`, `estimate.rs`, `restore.rs`)**:
   - Wire the new module into `SourceEstimate`, `CaptureReport`, and `RestoreReport`.
4. **Declarative UI Registry (`crates/gui/ui/src/lib/modules.ts` & `i18n.ts`)**:
   - Append one `SystemModulePlugin` entry to `SYSTEM_MODULES`. The Backup screen, Restore screen, Direct LAN Live Capture screen, live size estimator, and Summary audit report will render it automatically!

---

## Pre-PR Quality Checklist

Before opening a Pull Request, ensure all checks pass with **zero warnings**:

```powershell
# Rust formatting, strict pedantic/perf Clippy, rustdoc, and test suite
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
cargo test --workspace

# Svelte 5 + TypeScript diagnostics and production bundle build
cd crates\gui\ui
npm run check
npm run build
```

If your change modifies archive extraction, registry writes, or restore logic, consider running the automated clean-machine verification harness in Windows Sandbox:

```powershell
powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1 -Launch
```

---

## License

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Lemmigrate shall be dual-licensed under **MIT OR Apache-2.0** (see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)), without any additional terms or conditions.
