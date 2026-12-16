<p align="center"><img src="logos/logo.svg" alt="Lemmigrate" width="132"></p>

<h1 align="center">Lemmigrate</h1>

<p align="center"><b>Your Windows PC, moved cleanly to the next one.</b><br>An open-source Migration Assistant for Windows built in Rust: apps, Wi-Fi, wallpaper and personal folders — native, tiny (&lt; 13 MB) and verified.</p>

<p align="center">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases/tag/v0.3.0"><img src="https://img.shields.io/github/v/release/Zizarinr/Lemmigrate-vault?include_prereleases&style=for-the-badge&logo=github&label=release&color=4FA860" alt="Latest release"></a>
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases/download/v0.3.0/Lemmigrate_0.3.0_x64-setup.exe"><img src="https://img.shields.io/github/downloads/Zizarinr/Lemmigrate-vault/total?style=for-the-badge&label=downloads&color=0078D4" alt="Downloads"></a>
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Zizarinr/Lemmigrate-vault/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI" alt="CI Build"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Tauri%20v2-%3C%2013%20MB%20%C2%B7%20no%20Electron-4FA860?style=flat-square" alt="Tauri v2, under 13 MB, no Electron">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="License">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/stargazers"><img src="https://img.shields.io/github/stars/Zizarinr/Lemmigrate-vault?style=flat-square&logo=github&color=E3B341" alt="Stars"></a>
</p>

<p align="center">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases"><b>⬇ Download Lemmigrate</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#user-guide">User guide</a> ·
  <a href="#what-gets-migrated">What's inside</a> ·
  <a href="#command-line">CLI</a> ·
  <a href="#for-developers">For developers</a>
</p>

<p align="center">English | <a href="README.id.md">Bahasa Indonesia</a></p>

![Lemmigrate Mode Selection Dashboard](logos/captures/01-welcome-modes.png)

> [!WARNING]
> **Read this first.**
> - **Unsigned community binary:** Until open-source Authenticode signing is enrolled (see [packaging/SIGNING.md](packaging/SIGNING.md)), Windows SmartScreen may show an *Unrecognized app* prompt on first run (**More info → Run anyway**). Verify installer checksums against `SHA256SUMS.txt` attached to every release.
> - **Wi-Fi passwords inside `.lmg` files:** Exporting saved Wi-Fi networks (`netsh wlan export profile key=clear`) stores wireless keys in plaintext inside your `.lmg` archive so your new laptop reconnects automatically. Keep `.lmg` files private, or untick **Saved Wi-Fi Networks** when creating a shared backup.
> - **Download only from [GitHub Releases](https://github.com/Zizarinr/Lemmigrate-vault/releases).** Treat `.lmg` archives as a migration convenience, not your sole long-term backup.

## Why Lemmigrate

<table>
<tr>
<td width="33%" valign="top">🪶 <b>Tiny (&lt; 13 MB)</b><br>Native Rust core + Tauri v2 using Windows' built-in <code>WebView2</code>. No Electron, no .NET runtime bloat, and zero flashing background <code>cmd</code> windows.</td>
<td width="33%" valign="top">🛡️ <b>Verify First</b><br>Every file is SHA-256 hashed on capture and re-checked before restore writes a single byte. Existing files on your new PC are kept safe by default.</td>
<td width="33%" valign="top">📡 <b>USB-Free Wi-Fi / LAN</b><br>Stream directly between two PCs on the same Wi-Fi, mobile hotspot or Ethernet cable — encrypted end-to-end with a 6-digit PIN (<code>SPAKE2</code> + <code>ChaCha20-Poly1305</code>) and auto-resume.</td>
</tr>
<tr>
<td width="33%" valign="top">🧭 <b>Smart Folder Rescue</b><br>Detects relocated Windows Shell folders (<code>OneDrive</code>, secondary drives like <code>E:\Videos</code>) and automatically rescues files away from broken NTFS junctions or unlinked <code>OneDrive</code> roots.</td>
<td width="33%" valign="top">♿ <b>Accessible &amp; Transparent</b><br>Plain-language UI (<b>English</b> &amp; <b>Bahasa Indonesia</b>), Light/Dark/Auto themes, 112.5% Large Text scaling, keyboard navigation, and a drag-resizable <b><code>&gt;_</code> Live Command Log</b>.</td>
<td width="33%" valign="top">🦀 <b>Safe Modular Rust</b><br><code>#![forbid(unsafe_code)]</code> across the entire workspace, plug-and-play system modules, and identical engine behavior across GUI and CLI.</td>
</tr>
</table>

## User guide

Lemmigrate walks you through 4 clear steps (**1. Mode → 2. Select Data → 3. Transfer → 4. Done**) in two ways: **via a `.lmg` backup file** (USB / external drive) or **directly over Wi-Fi / LAN**.

### 1. Display, accessibility & resizable live terminal

Click **⚙ Display** in the top-right corner at any time to switch between **English** and **Indonesia**, **Light / Dark / Auto** themes, **Normal / Large** text size, or toggle the **`>_` Live Command Log**. Drag the green top bar of the terminal drawer up or down (or press `↑` / `↓` when focused) to resize it fluidly.

![Accessibility & Display menu with the resizable Live Command Log](logos/captures/02-accessibility-and-terminal.png)

### 2. Migrate using a `.lmg` backup file (USB / External Drive)

| Step A — Select folders & create `.lmg` (Old PC) | Step B — Pack & compress `.lmg` (Old PC) |
|---|---|
| ![Selecting personal folders and .lmg save location](logos/captures/03-backup-select-folders.png) | ![Live progress bar while packing a .lmg backup](logos/captures/04-backup-packing-progress.png) |

1. **On your old PC:** click **Back Up This PC**. Lemmigrate automatically sizes your `Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, and `Downloads` folders (including `OneDrive` locations), plus installed `winget` apps, saved Wi-Fi networks, and your desktop wallpaper. Pick where to save your `.lmg` file and press **Create Backup →**.
2. **On your new PC:** copy the `.lmg` file over via USB drive and click **Restore to This PC**.

| Step C — Check integrity first (New PC) | Step D — Verified summary & full restore (New PC) |
|---|---|
| ![Restore setup with Check File Integrity Only enabled](logos/captures/05-restore-safety-options.png) | ![Check Passed summary ready to start full restore](logos/captures/06-restore-integrity-verified.png) |

3. Leave **Check File Integrity Only (Simulation)** ticked first and press **Check Integrity Only →** to verify that every file survived the USB transfer without modifying your new PC.
4. Once **Check Passed — All Files Intact** appears, press **Start Full Restore Now →**. Existing files with matching names are preserved unless you explicitly tick **Replace existing files** (which asks for confirmation before running).

### 3. Direct Wi-Fi / LAN transfer (both PCs on, no USB drive)

Connect both PCs to the same Wi-Fi router, phone hotspot, or LAN switch, then choose **Direct Wi-Fi / LAN Transfer** on both machines:

| On the Old PC — Send & show 6-digit PIN | On the New PC — Scan network & enter PIN |
|---|---|
| ![Direct Wi-Fi/LAN Sender role on Old PC](logos/captures/07-direct-lan-sender.png) | ![Direct Wi-Fi/LAN Receiver role on New PC](logos/captures/08-direct-lan-receiver.png) |

1. **Old PC (`Send from Old PC`):** choose **Select Data Live** (no spare USB needed) or **Send Existing `.lmg` File**, then press **Show PIN →**. A 6-digit pairing PIN and fallback local IP address appear on screen.
2. **New PC (`Receive on New PC`):** press **Scan Network** to auto-discover the sender via mDNS (or type the shown `IP:PORT` if guest/campus Wi-Fi blocks multicast), enter the **6-Digit PIN Code**, and press **Connect & Receive →**.
3. If Wi-Fi drops mid-transfer, reconnecting automatically resumes from the exact `.part` byte offset without starting over. Once verified, click **Restore This Backup Now →**.

## Install

1. Download the Windows installer (`.msi` or `-setup.exe`) from [GitHub Releases](https://github.com/Zizarinr/Lemmigrate-vault/releases) (Windows 10 / 11, x64).
2. Run the installer and launch **Lemmigrate** from the Start Menu.
3. **Optional — Run as Admin:** Restoring personal files and desktop wallpaper works as a **Standard User**. When restoring **Applications (`winget`)** or system-wide **Wi-Fi profiles**, click **Run as Admin** in the top bar so Windows asks for UAC permission **once up front** instead of prompting on every installer.

**Hardware-aware by design:** On desktop PCs without a wireless card, or stripped Windows editions without `winget`, Lemmigrate detects the missing capability at startup (`No winget` / `No Wi-Fi` in the readiness bar) and cleanly disables those checkboxes instead of failing mid-restore.

## Remove

- Open **Windows Settings → Apps → Installed apps → Lemmigrate → Uninstall**.
- Lemmigrate runs zero background services, scheduled tasks, or shell hooks — uninstalling removes the ~12 MB app cleanly while leaving all your restored personal files, wallpaper, Wi-Fi networks, and `winget` apps untouched.

## What gets migrated

| Component | What you get | How it works in Windows |
|---|---|---|
| **Personal Folders** | `Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`, plus any custom folders (`+ Add Folder`) | Queries `HKCU\...\Explorer\User Shell Folders` to follow `OneDrive` or secondary-drive relocations (`E:\Videos`). Locked files (such as a running Outlook `.ost`) are logged and skipped non-fatally. If a target folder on the new PC is a broken NTFS junction or locked `OneDrive` sync root, files are automatically rescued to `%USERPROFILE%\Lemmigrate-Restored\<Folder>`. |
| **Installed Apps** | Reinstalls your catalogue of apps on the new PC (`apps/winget.json`) | Runs `winget export` on capture and `winget import --accept-package-agreements --accept-source-agreements` on restore. Records package IDs rather than copying raw `Program Files` binaries. |
| **Wi-Fi Networks** | Saved wireless SSIDs and credentials (`settings/wifi/*.xml`) | Exports via `netsh wlan export profile key=clear` and imports via `netsh wlan add profile` (`user=all` when elevated, automatically falling back to `user=current` for standard users). Skipped cleanly on Ethernet-only desktops. |
| **Desktop Wallpaper** | Active wallpaper image + fit/tile style (`settings/wallpaper.*` + `wallpaper_style.json`) | Reads `HKCU\Control Panel\Desktop` (`WallPaper`, `WallpaperStyle`, `TileWallpaper`), copies the image into `Pictures\Lemmigrate\`, restores style keys, and invokes Win32 `SystemParametersInfoW(SPI_SETDESKWALLPAPER)` so the desktop background updates live immediately. |

### What it does *not* do

- Copy installed `.exe` programs or proprietary app licenses outside the `winget` catalogue.
- Migrate browser cookies/sessions, Windows Credential Manager secrets, Outlook `.pst`/`.ost` mail stores, or arbitrary registry keys beyond wallpaper settings.
- Migrate across different Active Directory domains or non-Windows operating systems.

## Archive format (`.lmg`)

A `.lmg` file is a standard `zstd`-compressed tarball (`.tar.zst`) with `manifest.json` always placed first so `inspect` reads archive summaries in milliseconds without extracting user payloads. Even Windows' built-in `tar.exe` can inspect or unpack it directly:

```powershell
tar -tf Lemmigrate-Backup.lmg            # list contents
tar -xf Lemmigrate-Backup.lmg -C .\out   # extract manually
```

```text
Lemmigrate-Backup.lmg
├── manifest.json                 schema version, OS build + SHA-256 of every entry (always first)
├── apps/
│   └── winget.json               exported winget package manifest
├── files/
│   ├── Documents/...             canonical folder trees mapped cleanly across PCs
│   ├── Desktop/...
│   └── Pictures/...
└── settings/
    ├── wallpaper.jpg             captured desktop background image
    ├── wallpaper_style.json      WallpaperStyle & TileWallpaper registry values
    └── wifi/*.xml                exported WLAN profile XMLs
```

## Community & security

- **Found a bug or tested on a quirky laptop setup?** [Open an issue](https://github.com/Zizarinr/Lemmigrate-vault/issues/new/choose) with your Windows build and the output from **`>_` Live Command Log**. English and Bahasa Indonesia are both welcome.
- **Want to add a new migration module** (e.g. VS Code extensions, Windows Terminal `settings.json`, Git/SSH config)? Read [CONTRIBUTING.md](CONTRIBUTING.md) for the plug-and-play module guide.
- **Security disclosures:** Please follow [SECURITY.md](SECURITY.md) rather than posting public exploits involving path traversal, PIN pairing, or credential exposure.

---

## For developers

### Layout

```text
crates/
  core/             lemmigrate-core: typed Error, KnownFolders, SHA-256 scanner, zstd packager,
                    winget, wifi, wallpaper, UAC elevation, progress tokens, and network
                    (mDNS discovery + 6-digit SPAKE2 PAKE + ChaCha20-Poly1305 TCP streaming)
  cli/              lemmigrate.exe: clap v4 command-line interface & terminal progress reports
  gui/              lemmigrate-gui.exe: Tauri v2 backend, live command logger + Svelte 5 UI (ui/)
packaging/
  SIGNING.md        Authenticode / SignPath Foundation code-signing setup
  winget/           microsoft/winget-pkgs v1.6.0 manifests & SHA-256 updater script
sandbox/            automated Windows Sandbox (.wsb) & VM clean-machine restore test harness
logos/              brand vector/raster icons and user-guide screenshots (logos/captures/)
```

All migration logic lives in `crates/core` (zero `anyhow` in the library crate, external OS tools routed strictly through the testable `CommandRunner` trait with `CREATE_NO_WINDOW`). Workspace lints forbid `unsafe_code`, `unwrap_used`, `expect_used`, and undocumented public items.

### Build

Needs Windows 10/11 x64, **Rust stable (1.85+)** with the MSVC toolchain, and **Node.js 20+** (for the Svelte 5 + Tailwind CSS v4 frontend).

```powershell
# 1. Build the standalone CLI (target\release\lemmigrate.exe):
cargo build -p lemmigrate-cli --release

# 2. Run or build the Desktop GUI Wizard (crates\gui):
cd crates\gui\ui
npm install
npm run check          # svelte-check TypeScript + Svelte 5 diagnostics
npm run tauri:dev      # live development window
npm run tauri:build    # production .msi and NSIS -setup.exe installers
```

### Command line

Every GUI capability is also available headlessly via `lemmigrate.exe` for scripts, IT technicians, and Windows Sandbox automation:

```powershell
lemmigrate estimate [--dirs <DIRS>]
lemmigrate capture  --out D:\Backup.lmg [--dirs Documents,Desktop] [--no-apps] [--no-wifi] [--no-wallpaper]
lemmigrate inspect  --in  D:\Backup.lmg
lemmigrate restore  --in  D:\Backup.lmg --dry-run
lemmigrate restore  --in  D:\Backup.lmg --elevate [--to <DIR>] [--overwrite]

# USB-free encrypted LAN transfer from terminal:
lemmigrate send     [--in D:\Backup.lmg] [--pin 482910] [--port 53120] [--no-mdns]
lemmigrate receive  --pin 482-910 [--from 192.168.1.24:53120] --restore --elevate
```

### Quality gates & Windows Sandbox

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
$env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --no-deps
cargo test --workspace --locked

# Run clean-machine restore verification inside an isolated Windows Sandbox VM:
powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1 -Launch
```

Pushing any `v*` tag triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to test the workspace, build `.msi`, `-setup.exe`, and `lemmigrate.exe` release artifacts, compute `SHA256SUMS.txt`, and publish the GitHub Release.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.

---

<p align="center">
  <img src="logos/logo.svg" alt="" width="42"><br>
  <sub>Made with Rust &amp; Tauri v2 · <a href="https://github.com/Zizarinr/Lemmigrate-vault/issues/new/choose">Report a bug</a> · <a href="CONTRIBUTING.md">Contribute a module</a> · Star the repo if Lemmigrate saved your PC move</sub>
</p>
