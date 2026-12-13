# Lemmigrate — Master Roadmap (MVP to Production)

## Phase 1: Core Engine & CLI PoC (v0.1)
- Workspace Rust (`crates/core`, `crates/cli`).
- Fitur: `winget` export/import, Wi-Fi profile (`netsh`), wallpaper, folder user.
- Arsip `.lmg` (`.tar.zst`) + `manifest.json` (SHA-256) + `--dry-run`.
- **Exit Criteria:** Sukses capture di host & restore bersih di Windows Sandbox / VM.

## Phase 2: Desktop GUI MVP (v0.2)
- Tambah `crates/gui` pakai **Tauri v2 + Svelte 5 + Tailwind CSS v4** (lebih ringan dari React, aksesibel WCAG AA, dwibahasa ID/EN).
- UI Wizard ala macOS Migration Assistant:
  1. Pilih Mode (Backup Laptop Lama / Restore Laptop Baru).
  2. Checklist item (Apps, Folders, Settings) + estimasi total ukuran.
  3. Progress bar real-time (streaming event dari `crates/core` ke UI) + log error yang jelas.
- **Exit Criteria:** User non-teknis bisa migrasi lewat GUI tanpa sentuh terminal.

## Phase 3: Direct LAN / Wi-Fi Transfer (v0.3)
- Tambah modul `network` di `crates/core` untuk transfer antar-laptop tanpa flashdisk.
- **Discovery:** mDNS (`mdns-sd`) agar dua laptop di Wi-Fi sama otomatis saling deteksi.
- **Security:** Pairing pakai 6-digit PIN + enkripsi TLS (self-signed cert sementara) atau Noise Protocol.
- **Transfer:** Streaming `.tar.zst` langsung lewat TCP dengan fitur *resume* jika koneksi putus.
- **Exit Criteria:** Migrasi langsung dari Laptop A ke Laptop B di jaringan lokal yang sama.

## Phase 4: Open-Source & Production Release (v1.0)
- **Packaging:** Build installer `.msi` & `.exe` (NSIS) via Tauri bundler.
- **CI/CD:** GitHub Actions untuk auto-test (`cargo test`) dan auto-build release saat tag versi di-push.
- **Code Signing:** Daftar program gratis untuk open-source (seperti **SignPath.io**) agar installer tidak diblokir Windows SmartScreen.
- **Distribusi:**
  - Rilis di GitHub Releases.
  - Submit manifest ke `microsoft/winget-pkgs` (biar bisa di-install lewat `winget install Lemmigrate`).
- **Dokumen Open-Source:** `README.md` (dengan demo GIF), `LICENSE` (MIT/Apache 2.0), `CONTRIBUTING.md`, dan Issue Templates.