# Windows Code Signing Guide (SmartScreen Readiness)

Unsigned Windows installers (`.msi` and NSIS `-setup.exe`) trigger Microsoft Defender SmartScreen's *"Windows protected your PC"* warning until signed with a trusted **Authenticode Code Signing Certificate**.

Because Lemmigrate is 100% open-source (`MIT OR Apache-2.0`) and builds deterministically on GitHub-hosted runners (`.github/workflows/release.yml`), it qualifies for **SignPath Foundation's free open-source code signing program**.

---

## Option A — Free Open-Source Signing via SignPath.io (Recommended)

1. **Apply at [about.signpath.io/product/open-source](https://about.signpath.io/product/open-source)**:
   - Repository URL: `https://github.com/Zizarinr/Lemmigrate-vault`
   - License: `MIT OR Apache-2.0`
   - Build system: **GitHub Actions** (`.github/workflows/release.yml`)
2. **Configure SignPath Artifact Configuration**:
   - Sign inner binaries (`lemmigrate.exe`, `lemmigrate-gui.exe`) and outer installers (`*.msi`, `*-setup.exe`) using SHA-256 timestamping.
3. **Add GitHub Repository Secrets**:
   - `SIGNPATH_API_TOKEN`
   - `SIGNPATH_ORGANIZATION_ID`
4. **Enable the Signing Step in `.github/workflows/release.yml`**:
   - Insert ` signpath/github-action-submit-signing-request@v1 ` right before the `Stage release artifacts and generate SHA-256 checksums` step so `SHA256SUMS.txt` records the final signed installer hashes (which `winget-pkgs` also verifies!).

---

## Option B — Azure Trusted Signing / Standard PFX Certificate

Tauri v2 natively signs both the inner `lemmigrate-gui.exe` binary and the `.msi` / NSIS `.exe` bundles during `npm run tauri:build` whenever a thumbprint or `signCommand` is configured in `crates/gui/tauri.conf.json` under `bundle.windows`:

```json
"windows": {
  "certificateThumbprint": null,
  "digestAlgorithm": "sha256",
  "timestampUrl": "http://timestamp.digicert.com"
}
```
