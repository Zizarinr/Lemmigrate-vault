## Summary

<!-- Briefly describe what this PR changes and why. Link any related issue (e.g. Closes #12). -->

## Quality & Accessibility Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes (zero `unwrap`/`expect` in production code, zero `unsafe`)
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` passes
- [ ] `cargo test --workspace` passes (new unit/integration tests added via `FakeRunner` where applicable)
- [ ] *(If UI changed)* `npm run check` & `npm run build` in `crates/gui/ui` pass with 0 errors/warnings
- [ ] *(If UI changed)* Bilingual strings updated for both Indonesian (`id`) and English (`en`) in `i18n.ts`, and contrast checked in Light & Dark themes
