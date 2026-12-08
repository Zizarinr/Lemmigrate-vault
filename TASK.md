# Lemmigrate — Progress Log

Status as of **2026-12-08**. See [SPEC.md](SPEC.md) for the Phase 1 spec and
[ROADMAP.md](ROADMAP.md) for the four-phase plan.

> **Naming:** the project is **Lemmigrate**, spelled that way everywhere. It was
> written "LemmeGrate" in the original SPEC and ROADMAP, while the crates,
> library and binary were all `lemmigrate` from task 1 onward. The display name
> was settled on 2026-12-08 to match the code. The only functional change was
> the restore wallpaper folder, `Pictures/LemmeGrate` → `Pictures/Lemmigrate`;
> everything else was prose. Nothing had shipped, so no archive or machine
> depends on the old path.

---

## Phase 1 — Core Engine & CLI PoC (v0.1) — code complete

All five execution tasks from SPEC.md §7 are done, plus the wallpaper support
that SPEC.md §4 requires but §7 never listed as a task.

| # | Task | Status | Modules |
|---|------|--------|---------|
| 1 | Cargo workspace (`core`, `cli`) | done | — |
| 2 | `manifest` & `hasher` | done | `manifest.rs`, `hasher.rs`, `timestamp.rs` |
| 3 | `winget` & `wifi` wrappers | done | `process.rs`, `winget.rs`, `wifi.rs` |
| 4 | `packager` (tar + zstd) | done | `packager.rs` |
| 5 | Wire up `capture` / `restore --dry-run` | done | `scanner.rs`, `capture.rs`, `restore.rs`, `cli/` |
| — | Wallpaper (SPEC §4, unlisted in §7) | done | `wallpaper.rs` |

**Quality gates:** 159 tests pass (145 core + 14 CLI), plus 2 `#[ignore]`d
smoke tests that need a real host. `cargo clippy --workspace --all-targets --
-D warnings` is clean. `cargo fmt --check` is clean.

### Remaining before v0.1 ships

- [ ] **Clean restore in Windows Sandbox / VM** — the Phase 1 exit criterion.
      Needs a human: it installs software and rewrites network config, so it
      cannot be verified from a dev loop.
- [ ] Decide whether `winget import` should run elevated (it prompts per
      package otherwise).
- [ ] No CI yet; that is Phase 4.

---

## Layout

```
Cargo.toml                 workspace root, edition 2024
crates/
├── core/src/
│   ├── lib.rs
│   ├── manifest.rs        manifest.json schema, verification, path safety
│   ├── hasher.rs          streaming SHA-256
│   ├── timestamp.rs       RFC 3339 UTC without a date crate
│   ├── process.rs         CommandRunner trait, SystemRunner, FakeRunner
│   ├── winget.rs          winget export/import + winget.json parsing
│   ├── wifi.rs            netsh wlan export/import + profile XML parsing
│   ├── wallpaper.rs       registry read/write + image sniffing
│   ├── packager.rs        .lmg pack/unpack (tar + zstd)
│   ├── scanner.rs         hashes user folders in place
│   ├── capture.rs         capture orchestration
│   └── restore.rs         restore plan / apply
└── cli/src/
    ├── main.rs            command dispatch
    ├── args.rs            clap surface + path resolution
    └── report.rs          human-readable output
```

---

## Design decisions worth remembering

### User files are never staged
`packager::pack_entries` takes an explicit entry list, so `capture` streams the
user's folders straight from their original locations. Staging a copy first
would make a migration need **twice** the free space — fatal for the 100 GB
`Documents` case this tool exists to handle. The trade-off is that user files
are read twice (once to hash, once to pack). Only the small generated artifacts
(`winget.json`, Wi-Fi XML, wallpaper) are staged in a temp directory.

### `manifest.json` is always the first archive entry
`packager::read_manifest` can therefore describe any archive after reading a few
kilobytes instead of decompressing the whole thing. `write_archive` enforces the
ordering regardless of the order a caller supplies entries in.

### `--dry-run` is not a separate code path
`restore::prepare` extracts and verifies; `PreparedRestore::apply` executes.
A dry run is `prepare` without `apply`, so the plan a user reviews is literally
the plan that would run. There is no second implementation that can drift.

### No step may sink a migration
A machine with no `winget`, no wireless adapter, no wallpaper, or a file locked
by a running program still produces a restorable archive. Those outcomes become
`StepStatus::Skipped` with a reason, reported to the user, and the manifest
records what is actually present. Same on restore: one bad Wi-Fi profile does
not stop the others, and a `winget` failure does not stop file restore.

### External tools always go through `CommandRunner`
Nothing calls `std::process::Command` directly. `SystemRunner` runs for real;
`FakeRunner` scripts responses *and* side effects (the files a real
`winget export` would write), so command construction and output parsing are
tested without a Windows host. This is what lets Phase 4 run `cargo test` in CI
on any platform.

### `netsh` and `reg` parsing avoids localised prose
Wi-Fi profiles are read from the quoted segments `netsh` emits in every
language, never from English sentences. The wallpaper is matched on the
`WallPaper` value name and the `REG_SZ` type marker, neither of which `reg`
localises. This should hold on Indonesian Windows; **not yet verified** on a
non-English install.

### Extraction refuses the whole archive on a bad path
Every archive path goes through `manifest::normalize_archive_path`, which
rejects `..`, absolute paths and drive prefixes. A `.lmg` that attempts a
traversal is rejected entirely rather than partially extracted — an archive that
tries is not one to trust in part.

### Wallpaper presence is detected, not declared
SPEC.md §5 defines `apps_included` and `wifi_included` but no wallpaper flag.
Rather than change the documented schema, restore detects the wallpaper by
looking for `settings/wallpaper.{jpg,png,bmp}` in the extracted archive. This
also avoids the bug class fixed during task 3: a manifest claiming something the
archive does not actually contain. Schema stays at `0.1.0`.

---

## Verification performed

Beyond unit tests, the CLI was driven for real on Windows 11 build 26200:

| What | Result |
|------|--------|
| `capture` with real `winget` | 50 packages exported and parsed |
| `capture` with real wallpaper | 1 MB PNG archived, SHA-256 identical to the original |
| `restore --dry-run` | nothing written; destination not even created |
| `restore` (files) | restored files byte-identical to the originals |
| Default anti-clobber | `0 to write, 3 already present`; edited file untouched |
| `--overwrite` | replaces as asked |
| Truncated `.lmg` | rejected, exit 1, `incomplete frame`, nothing written |
| Non-archive file | rejected, exit 1, `Unknown frame descriptor` |
| Missing archive | rejected, exit 1 |
| Interoperability | Windows' bundled `bsdtar 3.8.4` lists and extracts `.lmg` directly |

**Not executed** (would change this machine): `winget import`, `netsh wlan add
profile`, and `wallpaper::import`. All three are covered by unit tests through
`FakeRunner`. Wi-Fi *export* was also left unrun because `key=clear` writes
plaintext Wi-Fi passwords to disk; `smoke_test_against_the_real_netsh` is
available for a deliberate run.

---

## Bugs found and fixed during development

1. **Lost error context** (task 3) — `CommandOutput::ensure_success` created a
   fresh error, so the stage context ("failed to export the installed app
   list") was discarded and users only saw `netsh exited with status 1`.
   Operations were split into private helpers with context attached at the
   public boundary; tests now assert on the whole `anyhow` chain via `{:#}`.
2. **`netsh` stdout was trusted** (task 5) — if `netsh` announced profiles it
   never wrote, the manifest would say `wifi_included: true` with no profiles in
   the archive. `capture_wifi` now cross-checks against what landed on disk.
3. **Mixed path separators** (task 5) — output showed
   `...\new\Documents/Kuliah/skripsi.md`. Functional on Windows, but sloppy for
   a tool whose output is mostly paths. Fixed with `manifest::resolve_under`.
4. **`parse_registry_value` bailed on the first line** (wallpaper) — a `?` on
   `split_once` inside the loop returned `None` from the whole function at the
   first non-matching line, so the real `reg query` output never parsed.

### Also worth knowing

`tar::Builder` refuses to *write* a `..` path, so the path-traversal defence
could not be tested through its API. `packager.rs` hand-builds a raw 512-byte
tar header for those tests, with `the_hostile_archive_helper_produces_a_readable_tar`
guarding against the traversal tests passing for the wrong reason.

---

## Deviations from SPEC.md

| Deviation | Reason |
|-----------|--------|
| Workspace root is this directory, not a nested `lemmigrate/` | avoids a redundant `<project folder>/lemmigrate/` nesting |
| Extra module `timestamp.rs` | `created_at` needs RFC 3339 and §3 lists no date crate, so the epoch conversion is ~50 lines of our own |
| Extra dependency `tempfile` | staging for generated artifacts and restore extraction, with RAII cleanup |
| Extra modules `process.rs`, `scanner.rs`, `capture.rs`, `restore.rs`, `wallpaper.rs` | §7 names tasks, not modules; these are how the tasks decompose |
| No `wallpaper_included` manifest field | keeps §5's schema literal — see "Wallpaper presence is detected" above |

---

## Phase 2+ — not started

Per ROADMAP.md: Tauri v2 GUI (v0.2), LAN transfer (v0.3), packaging and
open-source release (v1.0). `crates/core` was written so the GUI drives exactly
the same code paths as the CLI — `CaptureReport` / `RestorePlan` /
`RestoreReport` are the data a wizard would render.

A known gap for Phase 2: ROADMAP asks for a **size estimate** before capture and
**real-time progress events**. `scanner::scan` currently hashes everything up
front and returns in one shot; streaming progress will need a callback or
channel on the scan and pack loops.
