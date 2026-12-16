<p align="center"><img src="logos/logo.svg" alt="Lemmigrate" width="132"></p>

<h1 align="center">Lemmigrate</h1>

<p align="center"><b>Pindahkan isi PC Windows lama ke PC baru tanpa ribet.</b><br>Asisten Migrasi Windows sumber terbuka berbasis Rust: aplikasi, Wi-Fi, wallpaper, dan folder pribadi — ringan (&lt; 13 MB), aman, dan terverifikasi.</p>

<p align="center">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases"><img src="https://img.shields.io/github/v/release/Zizarinr/Lemmigrate-vault?include_prereleases&style=for-the-badge&logo=github&label=rilis&color=4FA860" alt="Rilis terbaru"></a>
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases"><img src="https://img.shields.io/github/downloads/Zizarinr/Lemmigrate-vault/total?style=for-the-badge&label=unduhan&color=0078D4" alt="Total unduhan"></a>
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Zizarinr/Lemmigrate-vault/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI" alt="Status CI"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/dibuat%20dengan-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/Tauri%20v2-%3C%2013%20MB%20%C2%B7%20tanpa%20Electron-4FA860?style=flat-square" alt="Tauri v2, di bawah 13 MB, tanpa Electron">
  <img src="https://img.shields.io/badge/lisensi-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="Lisensi">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/stargazers"><img src="https://img.shields.io/github/stars/Zizarinr/Lemmigrate-vault?style=flat-square&logo=github&color=E3B341" alt="Bintang GitHub"></a>
</p>

<p align="center">
  <a href="https://github.com/Zizarinr/Lemmigrate-vault/releases"><b>⬇ Unduh Lemmigrate</b></a> ·
  <a href="#instalasi">Instalasi</a> ·
  <a href="#panduan-pengguna">Panduan Pengguna</a> ·
  <a href="#apa-saja-yang-dipindahkan">Isi Migrasi</a> ·
  <a href="#baris-perintah-cli">CLI</a> ·
  <a href="#untuk-pengembang">Pengembang</a>
</p>

<p align="center"><a href="README.md">English</a> | Bahasa Indonesia</p>

![Halaman Utama Pemilihan Mode Lemmigrate](logos/captures/01-welcome-modes.png)

> [!WARNING]
> **Baca ini terlebih dahulu.**
> - **Peringatan SmartScreen:** Selama sertifikat *code-signing* komunitas belum aktif (lihat [packaging/SIGNING.md](packaging/SIGNING.md)), Windows SmartScreen mungkin menampilkan peringatan saat pertama dijalankan (**More info → Run anyway**). Cocokkan *hash* installer dengan `SHA256SUMS.txt` di halaman rilis.
> - **Sandi Wi-Fi di dalam file `.lmg`:** Agar laptop baru langsung tersambung otomatis, sandi Wi-Fi yang diekspor (`netsh wlan export profile key=clear`) tersimpan dalam teks biasa di dalam arsip `.lmg`. Simpan file `.lmg` di tempat pribadi, atau matikan centang **Jaringan & Sandi Wi-Fi** jika file akan dibagikan.
> - **Unduh hanya dari [GitHub Releases](https://github.com/Zizarinr/Lemmigrate-vault/releases).** Gunakan file `.lmg` sebagai sarana migrasi praktis, bukan satu-satunya cadangan jangka panjang Anda.

## Mengapa Lemmigrate

<table>
<tr>
<td width="33%" valign="top">🪶 <b>Ekstra Ringan (&lt; 13 MB)</b><br>Mesin Rust asli + Tauri v2 yang memanfaatkan <code>WebView2</code> bawaan Windows. Tanpa Electron, tanpa .NET tambahan, dan tanpa kedipan jendela <code>cmd</code> hitam.</td>
<td width="33%" valign="top">🛡️ <b>Cek Keutuhan Dulu</b><br>Setiap file dihitung sidik jarinya saat dicadangkan dan diperiksa ulang sebelum disalin ke PC baru. File yang sudah ada di PC baru tidak akan ditimpa secara bawaan.</td>
<td width="33%" valign="top">📡 <b>Tanpa USB? Lewat Wi-Fi / LAN</b><br>Kirim langsung antar dua PC di jaringan Wi-Fi, hotspot HP, atau kabel LAN yang sama — dienkripsi dengan kode PIN 6 angka (<code>SPAKE2</code> + <code>ChaCha20-Poly1305</code>) dan bisa <i>auto-resume</i>.</td>
</tr>
<tr>
<td width="33%" valign="top">🧭 <b>Penyelamat Folder Pintar</b><br>Otomatis mengenali folder pengguna yang pindah ke <code>OneDrive</code> atau drive kedua (<code>E:\Videos</code>), serta menyelamatkan file ke <code>Lemmigrate-Restored</code> jika folder tujuan di PC baru rusak/terkunci.</td>
<td width="33%" valign="top">♿ <b>Aksesibel &amp; Transparan</b><br>Bahasa sederhana (<b>Indonesia</b> &amp; <b>English</b>), tema Terang/Gelap/Otomatis, pembesaran teks 112.5%, navigasi keyboard, serta laci <b><code>&gt;_</code> Log Perintah Langsung</b> yang bisa ditarik ukurannya.</td>
<td width="33%" valign="top">🦀 <b>Modular &amp; Aman</b><br><code>#![forbid(unsafe_code)]</code> di seluruh kode Rust, modul sistem <i>plug-and-play</i>, serta mesin inti yang identik antara aplikasi desktop dan CLI.</td>
</tr>
</table>

## Panduan pengguna

Lemmigrate memandu perpindahan PC dalam 4 langkah jelas (**1. Mode → 2. Pilih Data → 3. Proses → 4. Selesai**) melalui dua cara: **memakai file cadangan `.lmg`** (flashdisk / harddisk eksternal) atau **transfer langsung lewat Wi-Fi / LAN**.

### 1. Menu tampilan, aksesibilitas & terminal yang fleksibel

Klik tombol **⚙ Tampilan / Display** di kanan atas kapan saja untuk mengganti **Bahasa** (`Indonesia` / `English`), **Tema Warna** (`Terang` / `Gelap` / `Otomatis`), **Ukuran Teks** (`Normal` / `Besar`), atau membuka **`>_` Log Terminal**. Tarik garis hijau di tepi atas terminal ke atas atau ke bawah untuk memperbesar maupun memperkecil ukurannya secara leluasa.

![Menu Aksesibilitas & Tampilan beserta Log Perintah Langsung](logos/captures/02-accessibility-and-terminal.png)

### 2. Migrasi memakai file cadangan `.lmg` (Flashdisk / Drive Eksternal)

| Langkah A — Pilih folder & lokasi simpan (PC Lama) | Langkah B — Proses pengemasan `.lmg` (PC Lama) |
|---|---|
| ![Memilih folder pribadi dan lokasi penyimpanan file .lmg](logos/captures/03-backup-select-folders.png) | ![Indikator kemajuan saat mengemas file cadangan .lmg](logos/captures/04-backup-packing-progress.png) |

1. **Di PC Lama:** pilih **Cadangkan PC Ini**. Lemmigrate otomatis menghitung ukuran `Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, dan `Downloads` (termasuk yang berada di `OneDrive`), daftar aplikasi `winget`, jaringan Wi-Fi, dan wallpaper. Tentukan lokasi simpan `.lmg` lalu klik **Buat Cadangan →**.
2. **Di PC Baru:** colokkan flashdisk berisi file `.lmg` tadi, buka Lemmigrate, lalu pilih **Pulihkan ke PC Ini**.

| Langkah C — Simulasi cek keutuhan file (PC Baru) | Langkah D — Hasil terverifikasi & mulai pulihkan (PC Baru) |
|---|---|
| ![Pengaturan pemulihan dengan opsi Cek Keutuhan File aktif](logos/captures/05-restore-safety-options.png) | ![Ringkasan pemeriksaan berhasil dan siap dipulihkan penuh](logos/captures/06-restore-integrity-verified.png) |

3. Biarkan opsi **Cek Keutuhan File Saja (Simulasi)** tetap tercentang di awal dan tekan **Cek Keutuhan Saja →** untuk memastikan seluruh isi file cadangan tidak rusak tanpa mengubah apa pun di PC baru.
4. Setelah muncul status **Terverifikasi**, klik **Mulai Pemulihan Sekarang →**. File lama dengan nama yang sama di PC baru tetap aman kecuali Anda mencentang opsi **Timpa file** (dilengkapi konfirmasi pengaman sebelum berjalan).

### 3. Transfer langsung lewat Wi-Fi / LAN (2 PC menyala, tanpa flashdisk)

Sambungkan PC lama dan PC baru ke Wi-Fi, hotspot HP, atau kabel LAN yang sama, lalu buka **Transfer Langsung Wi-Fi / LAN** di kedua perangkat:

| Di PC Lama — Kirim & tampilkan PIN 6 angka | Di PC Baru — Cari perangkat & masukkan PIN |
|---|---|
| ![Peran Pengirim Wi-Fi/LAN pada PC Lama](logos/captures/07-direct-lan-sender.png) | ![Peran Penerima Wi-Fi/LAN pada PC Baru](logos/captures/08-direct-lan-receiver.png) |

1. **PC Lama (`Kirim dari PC Lama`):** pilih **Pilih Data Langsung** (tanpa perlu membuat file di flashdisk dulu) atau **Kirim File `.lmg` yang Ada**, lalu klik **Tampilkan PIN →**. Layar akan menampilkan 6 angka PIN beserta alamat IP cadangan.
2. **PC Baru (`Terima di PC Baru`):** klik **Cari Perangkat / Scan Network** agar PC lama muncul otomatis (atau ketik `IP:PORT` secara manual bila router kampus/kantor memblokir mDNS), masukkan **Kode PIN 6 Angka**, lalu klik **Hubungkan & Terima →**.
3. Jika koneksi Wi-Fi sempat terputus di tengah jalan, pengiriman ulang otomatis melanjutkan dari posisi *byte* terakhir (`.part`) tanpa mengulang dari nol.

## Instalasi

1. Unduh installer Windows (`.msi` atau `-setup.exe`) dari [GitHub Releases](https://github.com/Zizarinr/Lemmigrate-vault/releases) (Windows 10 / 11, x64).
2. Jalankan installer lalu buka **Lemmigrate** dari Start Menu.
3. **Opsional — Buka sbg Admin:** Pemulihan file pribadi dan wallpaper berjalan normal sebagai **Pengguna Standar**. Jika ingin memulihkan **Aplikasi (`winget`)** atau **Wi-Fi** untuk seluruh pengguna sekaligus tanpa jendela konfirmasi berulang, klik tombol **Buka sbg Admin** di bar atas.

**Adaptif terhadap perangkat keras:** Pada PC rakitan tanpa kartu Wi-Fi atau Windows tanpa `winget`, Lemmigrate otomatis mendeteksinya sejak awal dan menonaktifkan centang terkait dengan rapi tanpa memicu error.

## Menghapus aplikasi

- Buka **Windows Settings → Apps → Installed apps → Lemmigrate → Uninstall**.
- Lemmigrate tidak memasang layanan latar belakang (*background service*) maupun *scheduled task* apa pun — proses *uninstall* menghapus aplikasi ~12 MB dengan bersih tanpa mengganggu file, Wi-Fi, wallpaper, atau aplikasi yang sudah dipulihkan.

## Apa saja yang dipindahkan

| Komponen | Yang Anda dapatkan | Cara kerja di Windows |
|---|---|---|
| **Folder Pribadi** | `Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`, serta folder tambahan (`+ Tambah Folder`) | Membaca `HKCU\...\Explorer\User Shell Folders` untuk mengikuti perpindahan folder ke `OneDrive` atau drive lain (`E:\Videos`). File yang sedang dikunci aplikasi aktif dilewati tanpa menggagalkan proses. Bila folder tujuan di PC baru memiliki *junction* rusak atau folder `OneDrive` yang mati/terkunci, file otomatis diselamatkan ke `%USERPROFILE%\Lemmigrate-Restored\<Folder>`. |
| **Aplikasi Terinstal** | Menginstal ulang daftar aplikasi Anda di PC baru (`apps/winget.json`) | Menjalankan `winget export` saat pencadangan dan `winget import` saat pemulihan berdasarkan ID paket resmi Windows Package Manager. |
| **Jaringan Wi-Fi** | Nama jaringan (SSID) dan sandi Wi-Fi tersimpan (`settings/wifi/*.xml`) | Mengekspor lewat `netsh wlan export profile key=clear` dan mengimpor lewat `netsh wlan add profile` (`user=all` saat Admin, otomatis turun ke `user=current` pada pengguna standar). |
| **Wallpaper Desktop** | Gambar latar aktif beserta gaya tampilan (`settings/wallpaper.*` + `wallpaper_style.json`) | Membaca `HKCU\Control Panel\Desktop`, menyalin gambar ke `Pictures\Lemmigrate\`, dan memanggil Win32 `SystemParametersInfoW(SPI_SETDESKWALLPAPER)` agar wallpaper langsung terganti detik itu juga. |

---

## Untuk pengembang

### Struktur proyek

```text
crates/
  core/             lemmigrate-core: mesin utama Rust (KnownFolders, SHA-256 scanner, zstd packager,
                    winget, wifi, wallpaper, UAC, serta transfer LAN mDNS + SPAKE2 + ChaCha20-Poly1305)
  cli/              lemmigrate.exe: antarmuka baris perintah berbasis clap v4
  gui/              lemmigrate-gui.exe: backend Tauri v2, live command logger + UI Svelte 5 (ui/)
packaging/          konfigurasi code-signing (SIGNING.md) & manifes microsoft/winget-pkgs
sandbox/            skrip uji otomatis pemulihan bersih di dalam Windows Sandbox (.wsb)
logos/              aset ikon resmi dan tangkapan layar panduan pengguna (logos/captures/)
```

### Membangun dari kode sumber

Membutuhkan Windows 10/11 x64, **Rust stable (1.85+)** (MSVC), dan **Node.js 20+**.

```powershell
# CLI (target\release\lemmigrate.exe):
cargo build -p lemmigrate-cli --release

# Aplikasi Desktop GUI (crates\gui):
cd crates\gui\ui
npm install
npm run check          # pemeriksaan tipe Svelte 5 + TypeScript
npm run tauri:dev      # mode pengembangan langsung
npm run tauri:build    # buat installer .msi dan -setup.exe produksi
```

### Baris perintah (CLI)

```powershell
lemmigrate estimate [--dirs <DIRS>]
lemmigrate capture  --out D:\Cadangan.lmg [--dirs Documents,Desktop] [--no-apps] [--no-wifi] [--no-wallpaper]
lemmigrate inspect  --in  D:\Cadangan.lmg
lemmigrate restore  --in  D:\Cadangan.lmg --dry-run
lemmigrate restore  --in  D:\Cadangan.lmg --elevate [--to <DIR>] [--overwrite]
lemmigrate send     [--in D:\Cadangan.lmg] [--pin 482910] [--no-mdns]
lemmigrate receive  --pin 482-910 [--from 192.168.1.24:53120] --restore --elevate
```

## Lisensi

Dilisensikan ganda di bawah [MIT](LICENSE-MIT) atau [Apache-2.0](LICENSE-APACHE) sesuai pilihan Anda.

---

<p align="center">
  <img src="logos/logo.svg" alt="" width="42"><br>
  <sub>Dibuat dengan Rust &amp; Tauri v2 · <a href="https://github.com/Zizarinr/Lemmigrate-vault/issues/new/choose">Laporkan masalah</a> · <a href="CONTRIBUTING.md">Kontribusi modul</a> · Beri ⭐ di GitHub jika Lemmigrate membantu migrasi PC Anda</sub>
</p>
