import type { ProgressPhase } from "./types";

export type Locale = "id" | "en";

export interface Copy {
  skipToMain: string;
  appTitle: string;
  appSubtitle: string;
  adminBadge: string;
  standardUserBadge: string;
  relaunchAdmin: string;
  demoModeBadge: string;
  themeGroupLabel: string;
  themeLight: string;
  themeDark: string;
  themeSystem: string;
  steps: {
    welcome: string;
    setup: string;
    progress: string;
    summary: string;
  };
  welcome: {
    heading: string;
    lead: string;
    backupTitle: string;
    backupDesc: string;
    backupAction: string;
    restoreTitle: string;
    restoreDesc: string;
    restoreAction: string;
    lanTitle: string;
    lanDesc: string;
    lanAction: string;
    detectedMachine: string;
  };
  backup: {
    heading: string;
    lead: string;
    scanningMachine: string;
    rescan: string;
    systemLegend: string;
    appsLabel: string;
    appsAvailable: string;
    appsUnavailable: string;
    wifiLabel: string;
    wifiUnavailable: string;
    wifiNote: string;
    wifiProfilesCount: (count: number) => string;
    wallpaperLabel: string;
    wallpaperNone: string;
    foldersLegend: string;
    addCustomFolder: string;
    folderMissing: string;
    filesCount: (count: number) => string;
    destinationLabel: string;
    destinationPlaceholder: string;
    browseSave: string;
    estimatedTotal: string;
    back: string;
    startBackup: string;
  };
  restore: {
    heading: string;
    lead: string;
    archiveLabel: string;
    archivePlaceholder: string;
    browseOpen: string;
    inspecting: string;
    sourceCardTitle: string;
    capturedFrom: string;
    capturedAt: string;
    archiveSize: string;
    categoriesLegend: string;
    appsToInstall: (count: number) => string;
    wifiToImport: (count: number) => string;
    wallpaperIncluded: string;
    notInArchive: string;
    foldersIncluded: (files: number) => string;
    destinationLabel: string;
    browseDest: string;
    optionsLegend: string;
    overwriteLabel: string;
    overwriteDesc: string;
    dryRunLabel: string;
    dryRunDesc: string;
    adminNoticeTitle: string;
    adminNoticeBody: string;
    back: string;
    startDryRun: string;
    startRestore: string;
  };
  lan: {
    heading: string;
    lead: string;
    roleLegend: string;
    sendRoleTitle: string;
    sendRoleDesc: string;
    receiveRoleTitle: string;
    receiveRoleDesc: string;
    sourceModeLegend: string;
    sourceLiveCapture: string;
    sourceExistingArchive: string;
    existingArchiveLabel: string;
    mdnsToggleLabel: string;
    mdnsToggleDesc: string;
    discoverLegend: string;
    scanNetwork: string;
    scanningNetwork: string;
    noPeersFound: string;
    selectPeer: string;
    selectedPeer: string;
    peerAddressLabel: string;
    peerAddressPlaceholder: string;
    pinLabel: string;
    pinPlaceholder: string;
    pinHint: string;
    saveArchiveLabel: string;
    saveArchivePlaceholder: string;
    back: string;
    startSend: string;
    startReceive: string;
  };
  progress: {
    backupHeading: string;
    restoreHeading: string;
    dryRunHeading: string;
    lanSendHeading: string;
    lanReceiveHeading: string;
    lead: string;
    pinPanelTitle: string;
    pinPanelHint: string;
    directIpLabel: string;
    mdnsActiveBadge: string;
    mdnsFallbackBadge: string;
    currentItem: string;
    preparing: string;
    cancel: string;
    cancelling: string;
    phases: Record<ProgressPhase, string>;
  };
  summary: {
    backupSuccessHeading: string;
    restoreSuccessHeading: string;
    dryRunSuccessHeading: string;
    lanSendSuccessHeading: string;
    lanReceiveSuccessHeading: string;
    cancelledHeading: string;
    errorHeading: string;
    cancelledLead: string;
    archiveLocation: string;
    peerRow: string;
    sha256Row: string;
    resumedRow: string;
    proceedToRestoreNow: string;
    compressedStats: (compressed: string, original: string, percent: number) => string;
    appsRow: string;
    wifiRow: string;
    wallpaperRow: string;
    filesRow: string;
    skippedPrefix: string;
    disabled: string;
    skippedFilesTitle: (count: number) => string;
    checksumIssuesTitle: (count: number) => string;
    wifiFailuresTitle: (count: number) => string;
    redirectedFoldersTitle: (count: number) => string;
    fileFailuresTitle: (count: number) => string;
    dryRunSummaryStats: (toWrite: number, toSkip: number) => string;
    runRealRestoreNow: string;
    technicalDetail: string;
    backToSetup: string;
    startOver: string;
  };
}

export const DICTIONARY: Record<Locale, Copy> = {
  id: {
    skipToMain: "Langsung ke konten utama",
    appTitle: "Lemmigrate",
    appSubtitle: "Asisten Migrasi Windows",
    adminBadge: "Mode Administrator",
    standardUserBadge: "Pengguna Standar",
    relaunchAdmin: "Buka sebagai Admin",
    demoModeBadge: "Pratinjau Browser",
    themeGroupLabel: "Tema Tampilan",
    themeLight: "Terang",
    themeDark: "Gelap",
    themeSystem: "Otomatis",
    steps: {
      welcome: "1. Mode",
      setup: "2. Pilihan Data",
      progress: "3. Proses",
      summary: "4. Selesai",
    },
    welcome: {
      heading: "Bagaimana Anda ingin memindahkan data PC ini?",
      lead: "Pindahkan daftar aplikasi, profil Wi-Fi, wallpaper, dan folder pribadi Anda antar-laptop Windows dengan verifikasi integritas SHA-256.",
      backupTitle: "Cadangkan PC Lama Ini",
      backupDesc: "Kumpulkan aplikasi terinstal, jaringan Wi-Fi, wallpaper, dan folder pilihan ke dalam satu file arsip .lmg.",
      backupAction: "Pilih untuk Cadangkan",
      restoreTitle: "Pulihkan ke PC Baru Ini",
      restoreDesc: "Buka arsip .lmg dari laptop lama Anda, periksa keutuhan tiap file (Dry Run), lalu terapkan dengan aman.",
      restoreAction: "Pilih untuk Pulihkan",
      lanTitle: "Transfer Langsung Wi-Fi / LAN",
      lanDesc: "Pindahkan data antar-laptop di jaringan lokal yang sama tanpa flashdisk — diamankan PIN 6 digit (SPAKE2) & auto-resume.",
      lanAction: "Pilih Transfer Langsung",
      detectedMachine: "Perangkat terdeteksi",
    },
    backup: {
      heading: "Pilih informasi yang ingin dicadangkan",
      lead: "Centang kategori dan folder yang akan dimasukkan ke arsip migrasi. File asli Anda tidak dipindahkan atau diubah.",
      scanningMachine: "Menghitung ukuran folder...",
      rescan: "Hitung Ulang",
      systemLegend: "Pengaturan & Aplikasi Sistem",
      appsLabel: "Daftar Aplikasi Terinstal (winget)",
      appsAvailable: "Siap diekspor lewat katalog Windows Package Manager",
      appsUnavailable: "winget tidak ditemukan di PC ini",
      wifiLabel: "Jaringan & Sandi Wi-Fi Tersimpan",
      wifiUnavailable: "Modul / kartu Wi-Fi tidak ditemukan di PC ini",
      wifiNote: "Perhatian: Sandi Wi-Fi disimpan dalam teks biasa agar bisa langsung tersambung di laptop baru. Simpan file .lmg di tempat pribadi.",
      wifiProfilesCount: (n) => `${n} jaringan tersimpan`,
      wallpaperLabel: "Wallpaper Desktop Aktif",
      wallpaperNone: "Tidak ada gambar wallpaper aktif",
      foldersLegend: "Folder Profil Pengguna",
      addCustomFolder: "+ Tambah Folder Lain...",
      folderMissing: "Tidak ada di PC ini",
      filesCount: (n) => `${n.toLocaleString("id-ID")} file`,
      destinationLabel: "Simpan file arsip (.lmg) ke",
      destinationPlaceholder: "Contoh: D:\\Migrasi-Laptop.lmg",
      browseSave: "Pilih Lokasi...",
      estimatedTotal: "Estimasi ukuran sebelum kompresi",
      back: "Kembali",
      startBackup: "Mulai Buat Arsip",
    },
    restore: {
      heading: "Pilih arsip dan pengaturan pemulihan",
      lead: "Lemmigrate memverifikasi hash SHA-256 seluruh isi arsip sebelum menyalin satu pun file ke perangkat ini.",
      archiveLabel: "File arsip sumber (.lmg)",
      archivePlaceholder: "Pilih file .lmg dari flashdisk atau drive eksternal...",
      browseOpen: "Pilih File .lmg...",
      inspecting: "Membaca ringkasan arsip...",
      sourceCardTitle: "Ringkasan Arsip Terdeteksi",
      capturedFrom: "Dibuat dari",
      capturedAt: "Waktu pembuatan",
      archiveSize: "Ukuran arsip",
      categoriesLegend: "Komponen yang Akan Dipulihkan",
      appsToInstall: (n) => `${n} paket aplikasi (winget import)`,
      wifiToImport: (n) => `${n} profil jaringan Wi-Fi`,
      wallpaperIncluded: "Termasuk di dalam arsip",
      notInArchive: "Tidak ada di arsip ini",
      foldersIncluded: (n) => `${n.toLocaleString("id-ID")} file pengguna`,
      destinationLabel: "Folder profil tujuan",
      browseDest: "Ubah Tujuan...",
      optionsLegend: "Keamanan & Mode Eksekusi",
      overwriteLabel: "Timpa file yang sudah ada di laptop ini (--overwrite)",
      overwriteDesc: "Secara bawaan tidak dicentang agar file kerja yang sudah ada di laptop baru tetap aman.",
      dryRunLabel: "Simulasi & Verifikasi Saja (Dry Run)",
      dryRunDesc: "Mengekstrak ke folder sementara dan mengecek semua checksum SHA-256 tanpa mengubah sistem.",
      adminNoticeTitle: "Tips: Jalankan sebagai Administrator untuk instalasi aplikasi mulus",
      adminNoticeBody: "Tanpa izin Administrator di awal, winget dapat memunculkan jendela konfirmasi UAC per aplikasi.",
      back: "Kembali",
      startDryRun: "Jalankan Verifikasi Dry Run",
      startRestore: "Mulai Pemulihan",
    },
    lan: {
      heading: "Transfer langsung antar-PC lewat Wi-Fi atau kabel LAN",
      lead: "Pastikan PC lama dan PC baru tersambung ke Wi-Fi, hotspot HP, atau switch LAN yang sama. Seluruh paket dienkripsi end-to-end (SPAKE2 + ChaCha20-Poly1305).",
      roleLegend: "Peran Perangkat Ini",
      sendRoleTitle: "Kirim dari PC Lama Ini (Pengirim)",
      sendRoleDesc: "Kemas data terpilih (atau pilih file .lmg) lalu tampilkan PIN 6 digit untuk PC baru.",
      receiveRoleTitle: "Terima di PC Baru Ini (Penerima)",
      receiveRoleDesc: "Deteksi PC lama lewat mDNS (atau ketik IP), masukkan PIN 6 digit, lalu unduh dengan auto-resume.",
      sourceModeLegend: "Sumber Data yang Akan Dikirim",
      sourceLiveCapture: "Kemas Langsung Tanpa Flashdisk",
      sourceExistingArchive: "Kirim File .lmg yang Sudah Ada",
      existingArchiveLabel: "Pilih file arsip (.lmg) untuk dikirim",
      mdnsToggleLabel: "Umumkan perangkat ini otomatis di jaringan lokal (mDNS)",
      mdnsToggleDesc: "Memudahkan PC baru menemukan laptop ini tanpa mengetik alamat IP secara manual.",
      discoverLegend: "Temukan PC Pengirim di Jaringan Lokal",
      scanNetwork: "Pindai Jaringan (mDNS)",
      scanningNetwork: "Memindai LAN...",
      noPeersFound: "Belum ada pengirim yang terdeteksi lewat mDNS. Anda tetap bisa mengisi alamat IP:PORT secara manual di bawah.",
      selectPeer: "Gunakan PC Ini",
      selectedPeer: "Terpilih",
      peerAddressLabel: "Alamat IP:PORT PC Lama",
      peerAddressPlaceholder: "Contoh: 192.168.1.24:53120",
      pinLabel: "Kode Pairing PIN 6 Digit",
      pinPlaceholder: "Contoh: 482-910",
      pinHint: "Masukkan 6 angka PIN yang tampil di layar PC pengirim.",
      saveArchiveLabel: "Simpan arsip terverifikasi (.lmg) di PC ini ke (opsional)",
      saveArchivePlaceholder: "Kosongkan untuk otomatis menyimpan ke folder Downloads\\Lemmigrate-Transfer.lmg",
      back: "Kembali",
      startSend: "Siapkan & Tampilkan PIN",
      startReceive: "Hubungkan & Terima Arsip",
    },
    progress: {
      backupHeading: "Sedang Membuat Arsip Migrasi...",
      restoreHeading: "Sedang Memulihkan ke PC Ini...",
      dryRunHeading: "Sedang Memverifikasi Keutuhan Arsip...",
      lanSendHeading: "Siap Mengirim Lewat Jaringan Lokal...",
      lanReceiveHeading: "Menerima Arsip Terenkripsi Lewat LAN...",
      lead: "Mohon jaga koneksi jaringan atau media penyimpanan tetap aktif selama proses berlangsung.",
      pinPanelTitle: "Kode Pairing PIN 6 Digit",
      pinPanelHint: "Masukkan PIN ini pada aplikasi Lemmigrate di PC baru Anda. Jika mDNS diblokir router, gunakan alamat IP langsung di bawah.",
      directIpLabel: "Alamat IP Langsung (Fallback)",
      mdnsActiveBadge: "mDNS Aktif",
      mdnsFallbackBadge: "IP Manual",
      currentItem: "Item aktif",
      preparing: "Menyiapkan proses...",
      cancel: "Batalkan Proses",
      cancelling: "Membatalkan dengan aman...",
      phases: {
        estimating: "Menghitung ukuran folder",
        exporting_apps: "Mengekspor daftar aplikasi (winget)",
        exporting_wifi: "Mengekspor profil jaringan Wi-Fi",
        capturing_wallpaper: "Menyalin wallpaper desktop",
        scanning_files: "Menghitung sidik jari SHA-256 file",
        packing_archive: "Mengompresi arsip .lmg (zstd)",
        extracting_archive: "Mengekstrak arsip ke ruang verifikasi",
        verifying_checksums: "Memverifikasi keutuhan SHA-256 tiap file",
        restoring_files: "Menyalin file ke folder tujuan",
        restoring_wifi: "Mengimpor profil jaringan Wi-Fi",
        restoring_wallpaper: "Menerapkan wallpaper desktop",
        restoring_apps: "Menginstal aplikasi lewat winget",
        waiting_for_peer: "Menunggu PC baru terhubung & memasukkan PIN",
        sending_archive: "Mengirim aliran arsip terenkripsi lewat TCP",
        receiving_archive: "Menerima aliran arsip terenkripsi lewat TCP",
        completed: "Selesai",
      },
    },
    summary: {
      backupSuccessHeading: "Arsip Migrasi Berhasil Dibuat",
      restoreSuccessHeading: "Pemulihan Selesai",
      dryRunSuccessHeading: "Verifikasi Dry Run Berhasil — Arsip Utuh",
      lanSendSuccessHeading: "Transfer Langsung LAN Selesai & Terverifikasi",
      lanReceiveSuccessHeading: "Arsip Berhasil Diterima & Diverifikasi SHA-256",
      cancelledHeading: "Proses Dibatalkan",
      errorHeading: "Proses Terhenti karena Kendala",
      cancelledLead: "Proses dihentikan atas permintaan Anda. Tidak ada file arsip rusak yang ditinggalkan.",
      archiveLocation: "Lokasi arsip",
      peerRow: "Perangkat mitra",
      sha256Row: "Sidik jari SHA-256",
      resumedRow: "Dilanjutkan dari (Auto-Resume)",
      proceedToRestoreNow: "Periksa & Pulihkan Arsip Ini Sekarang",
      compressedStats: (comp, orig, pct) => `${comp} dari ${orig} (dikompresi menjadi ${pct}%)`,
      appsRow: "Aplikasi",
      wifiRow: "Profil Wi-Fi",
      wallpaperRow: "Wallpaper",
      filesRow: "File Pengguna",
      skippedPrefix: "dilewati",
      disabled: "tidak dipilih",
      skippedFilesTitle: (n) => `${n} file tidak dapat dibaca (biasanya sedang dikunci program lain)`,
      checksumIssuesTitle: (n) => `${n} file gagal verifikasi SHA-256`,
      wifiFailuresTitle: (n) => `${n} profil Wi-Fi gagal diimpor`,
      redirectedFoldersTitle: (n) => `${n} folder dialihkan otomatis ke folder penyelamatan karena lokasi tujuan rusak/tidak ditemukan`,
      fileFailuresTitle: (n) => `${n} file tidak dapat ditulis ke tujuan (file lainnya tetap berhasil dipulihkan)`,
      dryRunSummaryStats: (w, s) => `${w.toLocaleString("id-ID")} file siap ditulis, ${s.toLocaleString("id-ID")} file sudah ada dan akan dipertahankan.`,
      runRealRestoreNow: "Lanjutkan Pemulihan Sungguhan Sekarang",
      technicalDetail: "Rincian teknis",
      backToSetup: "Kembali ke Pengaturan",
      startOver: "Kembali ke Halaman Awal",
    },
  },
  en: {
    skipToMain: "Skip to main content",
    appTitle: "Lemmigrate",
    appSubtitle: "Windows Migration Assistant",
    adminBadge: "Administrator",
    standardUserBadge: "Standard User",
    relaunchAdmin: "Relaunch as Admin",
    demoModeBadge: "Browser Preview",
    themeGroupLabel: "Color Theme",
    themeLight: "Light",
    themeDark: "Dark",
    themeSystem: "Auto",
    steps: {
      welcome: "1. Mode",
      setup: "2. Select Items",
      progress: "3. Transfer",
      summary: "4. Summary",
    },
    welcome: {
      heading: "How do you want to transfer your information?",
      lead: "Move your installed apps list, Wi-Fi networks, desktop wallpaper, and personal folders between Windows PCs with SHA-256 verification.",
      backupTitle: "Back Up This Old PC",
      backupDesc: "Capture your installed apps, saved Wi-Fi profiles, wallpaper, and chosen folders into a single .lmg archive.",
      backupAction: "Select Backup Mode",
      restoreTitle: "Restore onto This New PC",
      restoreDesc: "Inspect a .lmg archive from your previous PC, run a zero-risk dry-run checksum check, and restore safely.",
      restoreAction: "Select Restore Mode",
      lanTitle: "Direct Wi-Fi / LAN Transfer",
      lanDesc: "Stream directly between two Windows PCs on the same local network without a USB drive — secured by 6-digit PIN PAKE & auto-resume.",
      lanAction: "Select Direct Transfer",
      detectedMachine: "Detected host",
    },
    backup: {
      heading: "Select the information to back up",
      lead: "Check the categories and folders to pack into your migration archive. Your original files stay untouched.",
      scanningMachine: "Sizing user folders...",
      rescan: "Rescan",
      systemLegend: "System Settings & Applications",
      appsLabel: "Installed Applications (winget)",
      appsAvailable: "Ready to export via Windows Package Manager",
      appsUnavailable: "winget is not available on this PC",
      wifiLabel: "Saved Wi-Fi Networks & Keys",
      wifiUnavailable: "No Wi-Fi adapter / WLAN module detected on this PC",
      wifiNote: "Heads up: Wi-Fi passwords are stored in plaintext so networks reconnect automatically. Keep the .lmg file private.",
      wifiProfilesCount: (n) => `${n} saved network(s)`,
      wallpaperLabel: "Current Desktop Wallpaper",
      wallpaperNone: "No desktop wallpaper image set",
      foldersLegend: "User Profile Folders",
      addCustomFolder: "+ Add Another Folder...",
      folderMissing: "Not present on this PC",
      filesCount: (n) => `${n.toLocaleString("en-US")} file(s)`,
      destinationLabel: "Save archive (.lmg) to",
      destinationPlaceholder: "e.g. D:\\MyLaptopBackup.lmg",
      browseSave: "Browse...",
      estimatedTotal: "Estimated uncompressed size",
      back: "Back",
      startBackup: "Start Backup",
    },
    restore: {
      heading: "Choose archive and restore preferences",
      lead: "Lemmigrate re-verifies every SHA-256 digest before writing a single file to this PC.",
      archiveLabel: "Source archive (.lmg)",
      archivePlaceholder: "Select a .lmg file from your USB or external drive...",
      browseOpen: "Choose .lmg...",
      inspecting: "Reading archive header...",
      sourceCardTitle: "Detected Archive Overview",
      capturedFrom: "Captured from",
      capturedAt: "Created at",
      archiveSize: "Archive size",
      categoriesLegend: "Items to Restore",
      appsToInstall: (n) => `${n} application package(s) (winget import)`,
      wifiToImport: (n) => `${n} Wi-Fi network profile(s)`,
      wallpaperIncluded: "Included in archive",
      notInArchive: "Not present in this archive",
      foldersIncluded: (n) => `${n.toLocaleString("en-US")} user file(s)`,
      destinationLabel: "Destination profile root",
      browseDest: "Change...",
      optionsLegend: "Safety & Execution Mode",
      overwriteLabel: "Overwrite existing files at destination (--overwrite)",
      overwriteDesc: "Off by default so files you already created on this new PC are never clobbered.",
      dryRunLabel: "Verify Only (Dry Run)",
      dryRunDesc: "Extracts to a temporary folder and verifies every SHA-256 checksum without changing this PC.",
      adminNoticeTitle: "Tip: Authorize once as Administrator for unattended app installs",
      adminNoticeBody: "Without upfront Administrator elevation, winget may prompt for UAC confirmation on each installer.",
      back: "Back",
      startDryRun: "Run Dry-Run Verification",
      startRestore: "Start Restore",
    },
    lan: {
      heading: "Transfer directly between PCs over Wi-Fi or Ethernet",
      lead: "Connect both your old PC and new PC to the same Wi-Fi, mobile hotspot, or LAN switch. Every chunk is end-to-end encrypted (SPAKE2 + ChaCha20-Poly1305).",
      roleLegend: "This Computer's Role",
      sendRoleTitle: "Send from This Old PC (Sender)",
      sendRoleDesc: "Pack selected data on the fly (or choose an existing .lmg) and display a 6-digit pairing PIN.",
      receiveRoleTitle: "Receive on This New PC (Receiver)",
      receiveRoleDesc: "Auto-discover the old PC via mDNS (or enter its IP), verify the 6-digit PIN, and download with auto-resume.",
      sourceModeLegend: "Payload Source to Transmit",
      sourceLiveCapture: "Live Capture (No USB Required)",
      sourceExistingArchive: "Send an Existing .lmg File",
      existingArchiveLabel: "Select existing archive (.lmg) to stream",
      mdnsToggleLabel: "Announce this PC automatically on the local network (mDNS)",
      mdnsToggleDesc: "Lets the new PC discover this machine without typing IP addresses manually.",
      discoverLegend: "Discover Sender PC on Local Network",
      scanNetwork: "Scan Network (mDNS)",
      scanningNetwork: "Scanning LAN...",
      noPeersFound: "No sender found via mDNS yet. You can still enter the sender's IP:PORT manually below.",
      selectPeer: "Use This PC",
      selectedPeer: "Selected",
      peerAddressLabel: "Sender PC IP:PORT Address",
      peerAddressPlaceholder: "e.g. 192.168.1.24:53120",
      pinLabel: "6-Digit Pairing PIN",
      pinPlaceholder: "e.g. 482-910",
      pinHint: "Enter the 6-digit PIN shown on the sender PC's screen.",
      saveArchiveLabel: "Save verified archive (.lmg) locally to (optional)",
      saveArchivePlaceholder: "Leave blank to save to Downloads\\Lemmigrate-Transfer.lmg automatically",
      back: "Back",
      startSend: "Prepare & Display PIN",
      startReceive: "Connect & Receive Archive",
    },
    progress: {
      backupHeading: "Creating Migration Archive...",
      restoreHeading: "Restoring onto This PC...",
      dryRunHeading: "Verifying Archive Integrity...",
      lanSendHeading: "Direct LAN Sender Active...",
      lanReceiveHeading: "Receiving Encrypted Archive over LAN...",
      lead: "Please keep your network connection or external drives active until the operation completes.",
      pinPanelTitle: "6-Digit Pairing PIN",
      pinPanelHint: "Enter this PIN on the new PC in Lemmigrate. If your Wi-Fi router blocks mDNS multicast, enter the direct IP address below.",
      directIpLabel: "Direct IP Endpoint (Fallback)",
      mdnsActiveBadge: "mDNS Active",
      mdnsFallbackBadge: "Manual IP",
      currentItem: "Active item",
      preparing: "Preparing...",
      cancel: "Cancel",
      cancelling: "Cancelling safely...",
      phases: {
        estimating: "Measuring folder sizes",
        exporting_apps: "Exporting installed apps (winget)",
        exporting_wifi: "Exporting saved Wi-Fi profiles",
        capturing_wallpaper: "Copying desktop wallpaper",
        scanning_files: "Computing SHA-256 file digests",
        packing_archive: "Compressing .lmg archive (zstd)",
        extracting_archive: "Extracting archive to verification staging",
        verifying_checksums: "Verifying SHA-256 checksums",
        restoring_files: "Copying files to destination",
        restoring_wifi: "Importing Wi-Fi profiles",
        restoring_wallpaper: "Applying desktop wallpaper",
        restoring_apps: "Installing apps via winget",
        waiting_for_peer: "Waiting for new PC to connect & enter PIN",
        sending_archive: "Streaming encrypted archive over TCP",
        receiving_archive: "Receiving encrypted archive over TCP",
        completed: "Completed",
      },
    },
    summary: {
      backupSuccessHeading: "Migration Archive Created",
      restoreSuccessHeading: "Migration Complete",
      dryRunSuccessHeading: "Dry Run Passed — Archive Verified",
      lanSendSuccessHeading: "Direct LAN Transfer Completed & Verified",
      lanReceiveSuccessHeading: "Archive Received & SHA-256 Verified",
      cancelledHeading: "Operation Cancelled",
      errorHeading: "Operation Stopped",
      cancelledLead: "Stopped cleanly at your request. No corrupted archive was left behind.",
      archiveLocation: "Archive file",
      peerRow: "Partner device",
      sha256Row: "SHA-256 digest",
      resumedRow: "Resumed from offset",
      proceedToRestoreNow: "Inspect & Restore Received Archive Now",
      compressedStats: (comp, orig, pct) => `${comp} from ${orig} (compressed to ${pct}%)`,
      appsRow: "Applications",
      wifiRow: "Wi-Fi Profiles",
      wallpaperRow: "Wallpaper",
      filesRow: "User Files",
      skippedPrefix: "skipped",
      disabled: "disabled",
      skippedFilesTitle: (n) => `${n} file(s) could not be read (typically locked by a running app)`,
      checksumIssuesTitle: (n) => `${n} file(s) failed SHA-256 verification`,
      wifiFailuresTitle: (n) => `${n} Wi-Fi profile(s) failed to import`,
      redirectedFoldersTitle: (n) => `${n} folder(s) automatically rescued to fallback directory due to broken/missing target path`,
      fileFailuresTitle: (n) => `${n} file(s) could not be written (all remaining items restored cleanly)`,
      dryRunSummaryStats: (w, s) => `${w.toLocaleString("en-US")} file(s) ready to write, ${s.toLocaleString("en-US")} existing file(s) preserved.`,
      runRealRestoreNow: "Apply Full Restore Now",
      technicalDetail: "Technical details",
      backToSetup: "Back to Setup",
      startOver: "Return to Welcome",
    },
  },
};
