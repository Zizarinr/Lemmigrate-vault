import type { ProgressPhase } from "./types";

export type Locale = "id" | "en";

export interface Copy {
  skipToMain: string;
  appTitle: string;
  appSubtitle: string;
  footerTagline: string;
  adminBadge: string;
  standardUserBadge: string;
  relaunchAdmin: string;
  demoModeBadge: string;
  a11y: {
    menuButton: string;
    panelTitle: string;
    languageLabel: string;
    themeLabel: string;
    themeLight: string;
    themeDark: string;
    themeSystem: string;
    textSizeLabel: string;
    textNormal: string;
    textLarge: string;
    terminalLabel: string;
    terminalShow: string;
    terminalHide: string;
    terminalHeader: string;
    terminalClear: string;
    terminalEmpty: string;
    terminalResize: string;
  };
  confirm: {
    overwritePrompt: string;
    overwriteYes: string;
    cancelPrompt: string;
    cancelYes: string;
    keepRunning: string;
    dismiss: string;
  };
  steps: {
    welcome: string;
    setup: string;
    progress: string;
    summary: string;
  };
  welcome: {
    heading: string;
    lead: string;
    backupContext: string;
    backupTitle: string;
    backupDesc: string;
    backupAction: string;
    restoreContext: string;
    restoreTitle: string;
    restoreDesc: string;
    restoreAction: string;
    lanContext: string;
    lanTitle: string;
    lanDesc: string;
    lanAction: string;
    thisDevice: string;
    appsReady: string;
    appsMissing: string;
    wifiReady: string;
    wifiMissing: string;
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
    selectedCount: (selected: number, total: number) => string;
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
    integrityBadge: string;
    appsToInstall: (count: number) => string;
    wifiToImport: (count: number) => string;
    wallpaperIncluded: string;
    notInArchive: string;
    adminRecommendedBadge: string;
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
    activeRoleBadge: string;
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
    encryptedReadyHint: string;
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
    progressLabel: string;
    itemsCounter: string;
    dataCounter: string;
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
    statusSuccess: string;
    statusVerified: string;
    statusCancelled: string;
    statusError: string;
    cancelledLead: string;
    archiveLocation: string;
    peerRow: string;
    integrityRow: string;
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
    footerTagline: "Pindahkan data PC Windows dengan aman & terverifikasi",
    adminBadge: "Administrator",
    standardUserBadge: "Pengguna Standar",
    relaunchAdmin: "Buka sbg Admin",
    demoModeBadge: "Pratinjau",
    a11y: {
      menuButton: "Tampilan",
      panelTitle: "Aksesibilitas & Tampilan",
      languageLabel: "Bahasa",
      themeLabel: "Tema Warna",
      themeLight: "Terang",
      themeDark: "Gelap",
      themeSystem: "Otomatis",
      textSizeLabel: "Ukuran Teks",
      textNormal: "Normal",
      textLarge: "Besar",
      terminalLabel: "Log Terminal",
      terminalShow: "Tampilkan",
      terminalHide: "Sembunyikan",
      terminalHeader: "Log Perintah Langsung",
      terminalClear: "Bersihkan",
      terminalEmpty: "Belum ada aktivitas perintah.",
      terminalResize: "Tarik garis atas untuk mengubah tinggi terminal",
    },
    confirm: {
      overwritePrompt: "File dengan nama yang sama di PC ini akan ditimpa. Lanjutkan pemulihan?",
      overwriteYes: "Ya, Timpa & Pulihkan",
      cancelPrompt: "Hentikan proses yang sedang berjalan?",
      cancelYes: "Ya, Hentikan",
      keepRunning: "Lanjutkan Proses",
      dismiss: "Batal",
    },
    steps: {
      welcome: "1. Mode",
      setup: "2. Pilih Data",
      progress: "3. Proses",
      summary: "4. Selesai",
    },
    welcome: {
      heading: "Pilih cara memindahkan data PC Anda",
      lead: "Pindahkan aplikasi, Wi-Fi, wallpaper, dan folder pribadi antar-PC Windows.",
      backupContext: "Di PC Lama • Pakai USB / Drive",
      backupTitle: "Cadangkan PC Ini",
      backupDesc: "Simpan aplikasi, Wi-Fi, wallpaper, dan folder Anda ke satu file cadangan (.lmg).",
      backupAction: "Mulai Cadangkan",
      restoreContext: "Di PC Baru • Pakai File .lmg",
      restoreTitle: "Pulihkan ke PC Ini",
      restoreDesc: "Buka file cadangan dari PC lama, periksa keutuhan isinya, lalu pulihkan ke PC ini.",
      restoreAction: "Mulai Pulihkan",
      lanContext: "2 PC Menyala • Tanpa USB",
      lanTitle: "Transfer Langsung Wi-Fi / LAN",
      lanDesc: "Kirim data langsung antar dua PC di jaringan Wi-Fi atau kabel LAN yang sama dengan kode PIN.",
      lanAction: "Mulai Transfer",
      thisDevice: "Perangkat ini",
      appsReady: "Aplikasi Siap",
      appsMissing: "Tanpa winget",
      wifiReady: "Wi-Fi Siap",
      wifiMissing: "Tanpa Wi-Fi",
    },
    backup: {
      heading: "Pilih data yang ingin dicadangkan",
      lead: "File asli di PC ini tetap aman dan tidak berubah.",
      scanningMachine: "Menghitung...",
      rescan: "Hitung Ulang",
      systemLegend: "Aplikasi & Pengaturan",
      appsLabel: "Daftar Aplikasi Terinstal",
      appsAvailable: "Siap dicatat otomatis",
      appsUnavailable: "Manajer aplikasi (winget) tidak tersedia",
      wifiLabel: "Jaringan & Sandi Wi-Fi",
      wifiUnavailable: "Tidak ada modul Wi-Fi di PC ini",
      wifiNote: "Sandi Wi-Fi ikut disimpan agar PC baru langsung tersambung. Simpan file .lmg di tempat pribadi.",
      wifiProfilesCount: (n) => `${n} jaringan tersimpan`,
      wallpaperLabel: "Wallpaper Desktop",
      wallpaperNone: "Tidak ada gambar wallpaper aktif",
      foldersLegend: "Folder Pengguna",
      selectedCount: (sel, tot) => `${sel}/${tot} dipilih`,
      addCustomFolder: "+ Tambah Folder Lain",
      folderMissing: "Tidak ada",
      filesCount: (n) => `${n.toLocaleString("id-ID")} file`,
      destinationLabel: "Lokasi Simpan File Cadangan (.lmg)",
      destinationPlaceholder: "Contoh: D:\\Cadangan-PC.lmg",
      browseSave: "Pilih Lokasi",
      estimatedTotal: "Perkiraan total ukuran",
      back: "Kembali",
      startBackup: "Buat Cadangan",
    },
    restore: {
      heading: "Pilih file cadangan untuk dipulihkan",
      lead: "Keutuhan setiap file diperiksa otomatis sebelum disalin ke PC ini.",
      archiveLabel: "File Cadangan (.lmg)",
      archivePlaceholder: "Pilih file .lmg dari flashdisk atau drive...",
      browseOpen: "Pilih File",
      inspecting: "Membaca isi file cadangan...",
      sourceCardTitle: "Isi File Cadangan",
      capturedFrom: "Asal PC",
      capturedAt: "Dibuat pada",
      archiveSize: "Ukuran file",
      categoriesLegend: "Data yang Akan Dipulihkan",
      integrityBadge: "Dicek Otomatis",
      appsToInstall: (n) => `${n} aplikasi siap diinstal`,
      wifiToImport: (n) => `${n} jaringan Wi-Fi tersimpan`,
      wallpaperIncluded: "Tersedia",
      notInArchive: "Tidak ada di cadangan",
      adminRecommendedBadge: "Perlu Admin",
      foldersIncluded: (n) => `${n.toLocaleString("id-ID")} file pribadi`,
      destinationLabel: "Folder profil tujuan",
      browseDest: "Ubah",
      optionsLegend: "Opsi Keamanan",
      overwriteLabel: "Timpa file yang namanya sama di PC ini",
      overwriteDesc: "Biarkan mati agar file yang sudah ada di PC baru tidak tertimpa.",
      dryRunLabel: "Cek Keutuhan File Saja (Simulasi)",
      dryRunDesc: "Memeriksa apakah file cadangan utuh dan aman tanpa mengubah apa pun di PC ini.",
      adminNoticeTitle: "Disarankan buka sebagai Administrator",
      adminNoticeBody: "Agar instalasi aplikasi dan Wi-Fi berjalan otomatis tanpa jendela izin berulang.",
      back: "Kembali",
      startDryRun: "Cek Keutuhan Saja",
      startRestore: "Mulai Pulihkan",
    },
    lan: {
      heading: "Transfer langsung lewat Wi-Fi atau kabel LAN",
      lead: "Hubungkan PC lama dan PC baru ke Wi-Fi, hotspot HP, atau jaringan LAN yang sama.",
      roleLegend: "Peran PC Ini",
      activeRoleBadge: "Aktif",
      sendRoleTitle: "Kirim dari PC Lama",
      sendRoleDesc: "Pilih data lalu tampilkan 6 angka PIN untuk dimasukkan di PC baru.",
      receiveRoleTitle: "Terima di PC Baru",
      receiveRoleDesc: "Cari PC lama di jaringan, masukkan 6 angka PIN, lalu terima datanya.",
      sourceModeLegend: "Data yang Dikirim",
      sourceLiveCapture: "Pilih Data Langsung",
      sourceExistingArchive: "Kirim File .lmg yang Ada",
      existingArchiveLabel: "File cadangan (.lmg)",
      mdnsToggleLabel: "Tampilkan PC ini otomatis di jaringan lokal",
      mdnsToggleDesc: "Memudahkan PC baru menemukan perangkat ini tanpa mengetik alamat IP.",
      encryptedReadyHint: "Transfer dienkripsi otomatis dengan PIN 6 angka",
      discoverLegend: "Cari PC Pengirim",
      scanNetwork: "Cari Perangkat",
      scanningNetwork: "Mencari...",
      noPeersFound: "PC pengirim belum terlihat otomatis. Anda tetap bisa mengisi alamat IP di bawah.",
      selectPeer: "Pilih PC Ini",
      selectedPeer: "Dipilih",
      peerAddressLabel: "Alamat IP PC Lama",
      peerAddressPlaceholder: "Contoh: 192.168.1.24:53120",
      pinLabel: "Kode PIN 6 Angka",
      pinPlaceholder: "482-910",
      pinHint: "Masukkan 6 angka PIN yang muncul di layar PC lama.",
      saveArchiveLabel: "Simpan file cadangan di PC ini ke (opsional)",
      saveArchivePlaceholder: "Otomatis ke folder Downloads\\Lemmigrate-Transfer.lmg",
      back: "Kembali",
      startSend: "Tampilkan PIN",
      startReceive: "Hubungkan & Terima",
    },
    progress: {
      backupHeading: "Sedang Membuat File Cadangan...",
      restoreHeading: "Sedang Memulihkan Data...",
      dryRunHeading: "Sedang Memeriksa Keutuhan File...",
      lanSendHeading: "Siap Mengirim Data ke PC Baru...",
      lanReceiveHeading: "Sedang Menerima Data dari PC Lama...",
      lead: "Mohon jangan cabut drive atau putuskan jaringan sampai selesai.",
      progressLabel: "Kemajuan",
      itemsCounter: "File",
      dataCounter: "Ukuran",
      pinPanelTitle: "Masukkan PIN Ini di PC Baru",
      pinPanelHint: "Buka menu Terima di PC baru lalu ketik kode PIN di atas.",
      directIpLabel: "Alamat IP manual (jika PC tidak muncul otomatis)",
      mdnsActiveBadge: "Terlihat di Jaringan",
      mdnsFallbackBadge: "Pakai IP Manual",
      currentItem: "Sedang diproses",
      preparing: "Menyiapkan...",
      cancel: "Batalkan",
      cancelling: "Menghentikan...",
      phases: {
        estimating: "Menghitung ukuran folder",
        exporting_apps: "Mencatat daftar aplikasi",
        exporting_wifi: "Menyimpan profil Wi-Fi",
        capturing_wallpaper: "Menyalin wallpaper desktop",
        scanning_files: "Memeriksa & mendata file",
        packing_archive: "Mengemas file cadangan (.lmg)",
        extracting_archive: "Membuka file cadangan",
        verifying_checksums: "Memeriksa keutuhan setiap file",
        restoring_files: "Menyalin file ke folder tujuan",
        restoring_wifi: "Memasang jaringan Wi-Fi",
        restoring_wallpaper: "Memasang wallpaper desktop",
        restoring_apps: "Menginstal aplikasi",
        waiting_for_peer: "Menunggu PC baru memasukkan PIN",
        sending_archive: "Mengirim data terenkripsi",
        receiving_archive: "Menerima data terenkripsi",
        completed: "Selesai",
      },
    },
    summary: {
      backupSuccessHeading: "File Cadangan Selesai Dibuat",
      restoreSuccessHeading: "Pemulihan Data Selesai",
      dryRunSuccessHeading: "Pemeriksaan Selesai — Semua File Utuh",
      lanSendSuccessHeading: "Data Berhasil Dikirim",
      lanReceiveSuccessHeading: "Data Berhasil Diterima & Utuh",
      cancelledHeading: "Proses Dibatalkan",
      errorHeading: "Proses Terhenti",
      statusSuccess: "Berhasil",
      statusVerified: "Terverifikasi",
      statusCancelled: "Dibatalkan",
      statusError: "Kendala",
      cancelledLead: "Proses dihentikan dengan aman tanpa meninggalkan file rusak.",
      archiveLocation: "Lokasi file",
      peerRow: "Perangkat terhubung",
      integrityRow: "Kode keutuhan file",
      resumedRow: "Dilanjutkan dari",
      proceedToRestoreNow: "Pulihkan Data Ini Sekarang",
      compressedStats: (comp, orig, pct) => `${comp} dari ${orig} (${pct}%)`,
      appsRow: "Aplikasi",
      wifiRow: "Wi-Fi",
      wallpaperRow: "Wallpaper",
      filesRow: "File Pribadi",
      skippedPrefix: "dilewati",
      disabled: "tidak dipilih",
      skippedFilesTitle: (n) => `${n} file sedang dipakai program lain dan dilewati`,
      checksumIssuesTitle: (n) => `${n} file terdeteksi rusak atau tidak cocok`,
      wifiFailuresTitle: (n) => `${n} jaringan Wi-Fi gagal dipasang`,
      redirectedFoldersTitle: (n) => `${n} folder dialihkan otomatis ke folder penyelamatan`,
      fileFailuresTitle: (n) => `${n} file gagal ditulis (file lainnya tetap berhasil)`,
      dryRunSummaryStats: (w, s) =>
        `${w.toLocaleString("id-ID")} file siap disalin, ${s.toLocaleString("id-ID")} file lama tetap aman.`,
      runRealRestoreNow: "Mulai Pemulihan Sekarang",
      technicalDetail: "Rincian teknis",
      backToSetup: "Ubah Pengaturan",
      startOver: "Ke Halaman Awal",
    },
  },
  en: {
    skipToMain: "Skip to main content",
    appTitle: "Lemmigrate",
    appSubtitle: "Windows Migration Assistant",
    footerTagline: "Move your Windows PC data safely with automatic integrity checks",
    adminBadge: "Administrator",
    standardUserBadge: "Standard User",
    relaunchAdmin: "Run as Admin",
    demoModeBadge: "Preview",
    a11y: {
      menuButton: "Display",
      panelTitle: "Accessibility & Display",
      languageLabel: "Language",
      themeLabel: "Color Theme",
      themeLight: "Light",
      themeDark: "Dark",
      themeSystem: "Auto",
      textSizeLabel: "Text Size",
      textNormal: "Normal",
      textLarge: "Large",
      terminalLabel: "Terminal Log",
      terminalShow: "Show",
      terminalHide: "Hide",
      terminalHeader: "Live Command Log",
      terminalClear: "Clear",
      terminalEmpty: "No commands recorded yet.",
      terminalResize: "Drag top edge to resize terminal height",
    },
    confirm: {
      overwritePrompt: "Existing files with matching names on this PC will be replaced. Continue?",
      overwriteYes: "Yes, Replace & Restore",
      cancelPrompt: "Stop the operation currently in progress?",
      cancelYes: "Yes, Stop Now",
      keepRunning: "Keep Running",
      dismiss: "Cancel",
    },
    steps: {
      welcome: "1. Mode",
      setup: "2. Select Data",
      progress: "3. Transfer",
      summary: "4. Done",
    },
    welcome: {
      heading: "Choose how to move your PC data",
      lead: "Transfer your apps, Wi-Fi networks, wallpaper, and personal folders between Windows PCs.",
      backupContext: "On Old PC • Using USB / Drive",
      backupTitle: "Back Up This PC",
      backupDesc: "Save your apps list, Wi-Fi, wallpaper, and folders into one backup file (.lmg).",
      backupAction: "Start Backup",
      restoreContext: "On New PC • Have a .lmg File",
      restoreTitle: "Restore to This PC",
      restoreDesc: "Open a backup file from your old PC, check every file's integrity, and restore safely.",
      restoreAction: "Start Restore",
      lanContext: "Both PCs On • No USB Needed",
      lanTitle: "Direct Wi-Fi / LAN Transfer",
      lanDesc: "Send directly between two PCs on the same Wi-Fi or LAN cable using a 6-digit PIN.",
      lanAction: "Start Transfer",
      thisDevice: "This device",
      appsReady: "Apps Ready",
      appsMissing: "No winget",
      wifiReady: "Wi-Fi Ready",
      wifiMissing: "No Wi-Fi",
    },
    backup: {
      heading: "Choose what to back up",
      lead: "Your original files on this PC stay untouched.",
      scanningMachine: "Scanning...",
      rescan: "Rescan",
      systemLegend: "Apps & Settings",
      appsLabel: "Installed Applications",
      appsAvailable: "Ready to export automatically",
      appsUnavailable: "App manager (winget) is not installed",
      wifiLabel: "Saved Wi-Fi Networks & Passwords",
      wifiUnavailable: "No Wi-Fi hardware detected on this PC",
      wifiNote: "Wi-Fi passwords are included so your new PC reconnects automatically. Keep the .lmg file private.",
      wifiProfilesCount: (n) => `${n} saved network(s)`,
      wallpaperLabel: "Desktop Wallpaper",
      wallpaperNone: "No desktop wallpaper found",
      foldersLegend: "Personal Folders",
      selectedCount: (sel, tot) => `${sel}/${tot} selected`,
      addCustomFolder: "+ Add Folder",
      folderMissing: "Not found",
      filesCount: (n) => `${n.toLocaleString("en-US")} file(s)`,
      destinationLabel: "Save Backup File (.lmg) To",
      destinationPlaceholder: "e.g. D:\\PC-Backup.lmg",
      browseSave: "Browse",
      estimatedTotal: "Estimated total size",
      back: "Back",
      startBackup: "Create Backup",
    },
    restore: {
      heading: "Choose a backup file to restore",
      lead: "Every file is automatically checked for damage before anything is copied to this PC.",
      archiveLabel: "Backup File (.lmg)",
      archivePlaceholder: "Select a .lmg file from your USB or drive...",
      browseOpen: "Choose File",
      inspecting: "Reading backup contents...",
      sourceCardTitle: "Backup Contents",
      capturedFrom: "From PC",
      capturedAt: "Created",
      archiveSize: "File size",
      categoriesLegend: "Items to Restore",
      integrityBadge: "Auto-Verified",
      appsToInstall: (n) => `${n} app(s) ready to install`,
      wifiToImport: (n) => `${n} saved Wi-Fi network(s)`,
      wallpaperIncluded: "Included",
      notInArchive: "Not in backup",
      adminRecommendedBadge: "Admin",
      foldersIncluded: (n) => `${n.toLocaleString("en-US")} personal file(s)`,
      destinationLabel: "Target profile folder",
      browseDest: "Change",
      optionsLegend: "Safety Options",
      overwriteLabel: "Replace existing files with the same name",
      overwriteDesc: "Leave off so existing files on this new PC are kept safe.",
      dryRunLabel: "Check File Integrity Only (Simulation)",
      dryRunDesc: "Verifies that every file in the backup is intact without changing anything on this PC.",
      adminNoticeTitle: "Tip: Run as Administrator",
      adminNoticeBody: "Allows apps and Wi-Fi profiles to install smoothly without repeated permission prompts.",
      back: "Back",
      startDryRun: "Check Integrity Only",
      startRestore: "Start Restore",
    },
    lan: {
      heading: "Transfer directly over Wi-Fi or LAN cable",
      lead: "Connect both your old PC and new PC to the same Wi-Fi, hotspot, or LAN network.",
      roleLegend: "This PC's Role",
      activeRoleBadge: "Active",
      sendRoleTitle: "Send from Old PC",
      sendRoleDesc: "Choose your data and show a 6-digit PIN for the new PC.",
      receiveRoleTitle: "Receive on New PC",
      receiveRoleDesc: "Find the old PC on the network, enter the 6-digit PIN, and receive.",
      sourceModeLegend: "Data to Send",
      sourceLiveCapture: "Select Data Live",
      sourceExistingArchive: "Send Existing .lmg File",
      existingArchiveLabel: "Backup file (.lmg)",
      mdnsToggleLabel: "Make this PC visible automatically on local Wi-Fi/LAN",
      mdnsToggleDesc: "Lets the new PC find this device without typing an IP address.",
      encryptedReadyHint: "Transfer is encrypted automatically with a 6-digit PIN",
      discoverLegend: "Find Sender PC",
      scanNetwork: "Scan Network",
      scanningNetwork: "Scanning...",
      noPeersFound: "No sender detected automatically yet. You can still type its IP address below.",
      selectPeer: "Select PC",
      selectedPeer: "Selected",
      peerAddressLabel: "Old PC IP Address",
      peerAddressPlaceholder: "e.g. 192.168.1.24:53120",
      pinLabel: "6-Digit PIN Code",
      pinPlaceholder: "482-910",
      pinHint: "Enter the 6-digit PIN shown on the old PC.",
      saveArchiveLabel: "Save received backup file to (optional)",
      saveArchivePlaceholder: "Defaults to Downloads\\Lemmigrate-Transfer.lmg",
      back: "Back",
      startSend: "Show PIN",
      startReceive: "Connect & Receive",
    },
    progress: {
      backupHeading: "Creating Backup File...",
      restoreHeading: "Restoring Your Data...",
      dryRunHeading: "Checking File Integrity...",
      lanSendHeading: "Ready to Send to New PC...",
      lanReceiveHeading: "Receiving Data from Old PC...",
      lead: "Please keep your drive plugged in or network connected until finished.",
      progressLabel: "Progress",
      itemsCounter: "Items",
      dataCounter: "Data",
      pinPanelTitle: "Enter This PIN on Your New PC",
      pinPanelHint: "Open Receive on the new PC and enter the 6-digit PIN above.",
      directIpLabel: "Manual IP address (if automatic discovery is blocked)",
      mdnsActiveBadge: "Visible on LAN",
      mdnsFallbackBadge: "Manual IP",
      currentItem: "Current item",
      preparing: "Preparing...",
      cancel: "Cancel",
      cancelling: "Stopping...",
      phases: {
        estimating: "Measuring folder sizes",
        exporting_apps: "Saving installed apps list",
        exporting_wifi: "Saving Wi-Fi networks",
        capturing_wallpaper: "Copying desktop wallpaper",
        scanning_files: "Checking & indexing files",
        packing_archive: "Packing backup file (.lmg)",
        extracting_archive: "Opening backup file",
        verifying_checksums: "Checking integrity of every file",
        restoring_files: "Copying files to folders",
        restoring_wifi: "Importing Wi-Fi networks",
        restoring_wallpaper: "Applying desktop wallpaper",
        restoring_apps: "Installing applications",
        waiting_for_peer: "Waiting for new PC to enter PIN",
        sending_archive: "Sending encrypted data",
        receiving_archive: "Receiving encrypted data",
        completed: "Completed",
      },
    },
    summary: {
      backupSuccessHeading: "Backup File Created",
      restoreSuccessHeading: "Restore Complete",
      dryRunSuccessHeading: "Check Passed — All Files Intact",
      lanSendSuccessHeading: "Transfer Sent Successfully",
      lanReceiveSuccessHeading: "Transfer Received & Verified",
      cancelledHeading: "Cancelled",
      errorHeading: "Operation Stopped",
      statusSuccess: "Done",
      statusVerified: "Verified",
      statusCancelled: "Cancelled",
      statusError: "Issue",
      cancelledLead: "Stopped safely at your request without leaving corrupted files.",
      archiveLocation: "File location",
      peerRow: "Connected PC",
      integrityRow: "File integrity code",
      resumedRow: "Resumed from",
      proceedToRestoreNow: "Restore This Backup Now",
      compressedStats: (comp, orig, pct) => `${comp} from ${orig} (${pct}%)`,
      appsRow: "Applications",
      wifiRow: "Wi-Fi",
      wallpaperRow: "Wallpaper",
      filesRow: "Personal Files",
      skippedPrefix: "skipped",
      disabled: "not selected",
      skippedFilesTitle: (n) => `${n} file(s) were in use by another app and skipped`,
      checksumIssuesTitle: (n) => `${n} file(s) failed integrity verification`,
      wifiFailuresTitle: (n) => `${n} Wi-Fi network(s) failed to import`,
      redirectedFoldersTitle: (n) => `${n} folder(s) rescued automatically to fallback folder`,
      fileFailuresTitle: (n) => `${n} file(s) could not be written (remaining items succeeded)`,
      dryRunSummaryStats: (w, s) =>
        `${w.toLocaleString("en-US")} file(s) ready to copy, ${s.toLocaleString("en-US")} existing file(s) kept safe.`,
      runRealRestoreNow: "Start Full Restore Now",
      technicalDetail: "Technical details",
      backToSetup: "Back to Settings",
      startOver: "Back to Home",
    },
  },
};
