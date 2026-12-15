import { Channel, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { createLogChannel, terminalStore } from "./terminal.svelte";
import type {
  ArchiveSummary,
  CaptureReport,
  CaptureRequest,
  DiscoveredPeer,
  EnvironmentInfo,
  ErrorInfo,
  FolderEstimate,
  LanReceiveRequest,
  LanSendEvent,
  LanSendOutcome,
  LanSendRequest,
  ProgressEvent,
  ReceiveReport,
  RestoreOutcome,
  RestoreRequest,
  SourceEstimate,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function normalizeError(err: unknown): ErrorInfo {
  if (err && typeof err === "object" && "code" in err && "message" in err) {
    const typed = err as ErrorInfo;
    return {
      code: String(typed.code),
      message: String(typed.message),
      detail: String(typed.detail ?? typed.message),
    };
  }
  const message = err instanceof Error ? err.message : String(err);
  return {
    code: "unexpected_error",
    message,
    detail: message,
  };
}

export async function getEnvironmentInfo(): Promise<EnvironmentInfo> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", "[init] probing Windows environment (browser preview)");
    terminalStore.log("cmd", '$ reg query "HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"');
    terminalStore.log("cmd", "$ net session");
    terminalStore.log("info", "[uac] running with standard user token");
    terminalStore.log("cmd", "$ winget --version");
    terminalStore.log("cmd", "$ netsh wlan show interfaces");
    terminalStore.log("ok", "[ok] host ready: Windows 11 (build 26200)");
    return {
      user_profile: "C:\\Users\\DemoUser",
      source_os: "Windows 11 (build 26200)",
      is_elevated: false,
      winget_available: true,
      wifi_available: true,
      default_folders: ["Documents", "Desktop", "Pictures", "Music", "Videos", "Downloads"],
      modules: [
        { id: "apps", code: "MOD.01", archive_prefix: "apps/winget.json", requires_admin_on_restore: true, contains_sensitive_data: false },
        { id: "wifi", code: "MOD.02", archive_prefix: "settings/wifi", requires_admin_on_restore: true, contains_sensitive_data: true },
        { id: "wallpaper", code: "MOD.03", archive_prefix: "settings/wallpaper", requires_admin_on_restore: false, contains_sensitive_data: false },
      ],
    };
  }
  return invoke<EnvironmentInfo>("get_environment_info", {
    onLog: createLogChannel(),
  });
}

export async function estimateMachine(
  onProgress?: (event: ProgressEvent) => void,
  directories?: string[],
): Promise<SourceEstimate> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", "[scan] estimating user folders & system modules");
    terminalStore.log(
      "cmd",
      '$ reg query "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders"',
    );
    terminalStore.log("cmd", "$ netsh wlan show profiles");
    onProgress?.({
      phase: "estimating",
      items_done: 3,
      items_total: 6,
      bytes_done: 1_450_000_000,
      bytes_total: null,
      current_item: "Pictures",
    });
    await new Promise((r) => setTimeout(r, 250));
    terminalStore.log("ok", "[ok] discovered 1453 files (5.91 GB)");
    return {
      source_os: "Windows 11 (build 26200)",
      is_elevated: false,
      winget_available: true,
      wifi_available: true,
      wifi_profiles: ["Rumah_5GHz", "Kantor_Utama", "Tethering_HP"],
      wallpaper_path: "C:\\Users\\DemoUser\\AppData\\Roaming\\Microsoft\\Windows\\Themes\\TranscodedWallpaper",
      wallpaper_bytes: 1_420_800,
      folders: [
        { name: "Documents", path: "C:\\Users\\DemoUser\\Documents", exists: true, files: 842, bytes: 1_920_400_000, skipped: 0 },
        { name: "Desktop", path: "C:\\Users\\DemoUser\\Desktop", exists: true, files: 24, bytes: 48_200_000, skipped: 0 },
        { name: "Pictures", path: "C:\\Users\\DemoUser\\Pictures", exists: true, files: 510, bytes: 2_410_000_000, skipped: 0 },
        { name: "Music", path: "C:\\Users\\DemoUser\\Music", exists: false, files: 0, bytes: 0, skipped: 0 },
        { name: "Videos", path: "C:\\Users\\DemoUser\\Videos", exists: true, files: 12, bytes: 890_000_000, skipped: 0 },
        { name: "Downloads", path: "C:\\Users\\DemoUser\\Downloads", exists: true, files: 65, bytes: 640_000_000, skipped: 0 },
      ],
      total_files: 1453,
      total_bytes: 5_910_020_800,
    };
  }

  const channel = new Channel<ProgressEvent>();
  if (onProgress) {
    channel.onmessage = onProgress;
  }
  return invoke<SourceEstimate>("estimate_machine", {
    directories: directories ?? null,
    onEvent: channel,
    onLog: createLogChannel(),
  });
}

export async function measureFolder(path: string): Promise<FolderEstimate> {
  if (!isTauriRuntime()) {
    const leaf = path.split(/[\\/]/).filter(Boolean).pop() ?? path;
    terminalStore.log("info", `[scan] measuring folder: ${path}`);
    return {
      name: leaf,
      path,
      exists: true,
      files: 128,
      bytes: 256_000_000,
      skipped: 0,
    };
  }
  return invoke<FolderEstimate>("measure_folder", { path });
}

export async function inspectArchive(archivePath: string): Promise<ArchiveSummary> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", `[inspect] reading archive header: ${archivePath}`);
    await new Promise((r) => setTimeout(r, 180));
    terminalStore.log("ok", "[ok] archive valid: 1453 files, 5 app packages, 3 Wi-Fi profiles");
    return {
      archive_bytes: 3_620_000_000,
      manifest: {
        schema_version: "0.1.0",
        created_at: new Date().toISOString(),
        source_os: "Windows 11 (build 26200)",
        apps_included: true,
        wifi_included: true,
        files: [],
      },
      packages: ["Git.Git", "Mozilla.Firefox", "Microsoft.VisualStudioCode", "7zip.7zip", "VideoLAN.VLC"],
      wifi_profile_count: 3,
      wallpaper_entry: "settings/wallpaper.jpg",
      user_file_count: 1453,
      folders: [
        { name: "Desktop", file_count: 24 },
        { name: "Documents", file_count: 842 },
        { name: "Downloads", file_count: 65 },
        { name: "Pictures", file_count: 510 },
        { name: "Videos", file_count: 12 },
      ],
    };
  }
  return invoke<ArchiveSummary>("inspect_archive", {
    archivePath,
    onLog: createLogChannel(),
  });
}

export async function startCapture(
  request: CaptureRequest,
  onProgress: (event: ProgressEvent) => void,
): Promise<CaptureReport> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", `[capture] creating backup archive -> ${request.archive_path}`);
    if (request.selection.apps) {
      terminalStore.log("cmd", '$ winget export -o "%TEMP%\\winget.json" --accept-source-agreements');
    }
    if (request.selection.wifi) {
      terminalStore.log("cmd", '$ netsh wlan export profile key=clear folder="%TEMP%\\wifi"');
    }
    const mockStages: ProgressEvent[] = [
      { phase: "exporting_apps", items_done: 0, items_total: null, bytes_done: 0, bytes_total: null, current_item: "winget export" },
      { phase: "exporting_wifi", items_done: 0, items_total: null, bytes_done: 0, bytes_total: null, current_item: "netsh wlan" },
      { phase: "scanning_files", items_done: 700, items_total: 1453, bytes_done: 2_800_000_000, bytes_total: 5_910_000_000, current_item: "files/Documents/Kuliah/skripsi.docx" },
      { phase: "packing_archive", items_done: 1453, items_total: 1458, bytes_done: 5_910_000_000, bytes_total: 5_910_020_800, current_item: "files/Pictures/wisuda.png" },
      { phase: "completed", items_done: 1458, items_total: 1458, bytes_done: 5_910_020_800, bytes_total: 5_910_020_800, current_item: null },
    ];
    for (const stage of mockStages) {
      onProgress(stage);
      await new Promise((r) => setTimeout(r, 380));
    }
    terminalStore.log("ok", `[ok] backup written: ${request.archive_path} (1453 files)`);
    return {
      archive_path: request.archive_path,
      source_os: "Windows 11 (build 26200)",
      apps: request.selection.apps ? { status: "done", detail: "48 packages" } : { status: "disabled" },
      wifi: request.selection.wifi ? { status: "done", detail: "3 profiles" } : { status: "disabled" },
      wallpaper: request.selection.wallpaper ? { status: "done", detail: "settings/wallpaper.jpg" } : { status: "disabled" },
      files: 1453,
      file_bytes: 5_910_000_000,
      skipped: [],
      pack: {
        files: 1458,
        uncompressed_bytes: 5_910_020_800,
        archive_bytes: 3_720_000_000,
        skipped: [],
      },
    };
  }

  const channel = new Channel<ProgressEvent>();
  channel.onmessage = onProgress;
  return invoke<CaptureReport>("start_capture", {
    request,
    onEvent: channel,
    onLog: createLogChannel(),
  });
}

export async function startRestore(
  request: RestoreRequest,
  onProgress: (event: ProgressEvent) => void,
): Promise<RestoreOutcome> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", `[verify] extracting & checking file integrity: ${request.archive_path}`);
    const stages: ProgressEvent[] = [
      { phase: "extracting_archive", items_done: 600, items_total: null, bytes_done: 2_100_000_000, bytes_total: null, current_item: "files/Documents/notes.txt" },
      { phase: "verifying_checksums", items_done: 1458, items_total: 1458, bytes_done: 5_910_020_800, bytes_total: 0, current_item: "files/Pictures/wisuda.png" },
    ];
    if (!request.dry_run) {
      stages.push(
        { phase: "restoring_files", items_done: 1453, items_total: 1453, bytes_done: 5_910_000_000, bytes_total: 5_910_000_000, current_item: "C:\\Users\\DemoUser\\Documents\\notes.txt" },
        { phase: "restoring_wifi", items_done: 3, items_total: 3, bytes_done: 0, bytes_total: 0, current_item: "Rumah_5GHz" },
        { phase: "restoring_apps", items_done: 0, items_total: 5, bytes_done: 0, bytes_total: 0, current_item: "winget import" },
      );
    }
    stages.push({ phase: "completed", items_done: 1, items_total: 1, bytes_done: 1, bytes_total: 1, current_item: null });

    for (const stage of stages) {
      onProgress(stage);
      await new Promise((r) => setTimeout(r, 380));
    }

    if (!request.dry_run) {
      if (request.selection.wifi) {
        terminalStore.log("cmd", '$ netsh wlan add profile filename="Wi-Fi-Rumah_5GHz.xml" user=all');
      }
      if (request.selection.wallpaper) {
        terminalStore.log("cmd", '$ powershell.exe -NoProfile -Command "[Win32::SystemParametersInfo SPI_SETDESKWALLPAPER]"');
      }
      if (request.selection.apps) {
        terminalStore.log("cmd", '$ winget import -i "%TEMP%\\winget.json" --accept-package-agreements');
      }
    }

    const plan = {
      manifest: {
        schema_version: "0.1.0",
        created_at: new Date().toISOString(),
        source_os: "Windows 11 (build 26200)",
        apps_included: true,
        wifi_included: true,
        files: [],
      },
      files: [
        { archive_path: "files/Documents/notes.txt", destination: "C:\\Users\\DemoUser\\Documents\\notes.txt", action: "create" as const },
      ],
      packages: ["Git.Git", "Mozilla.Firefox"],
      wifi_profiles: ["Rumah_5GHz", "Kantor_Utama"],
      wallpaper: "C:\\Users\\DemoUser\\Pictures\\Lemmigrate\\wallpaper.jpg",
      issues: [],
      redirected_folders: [],
    };

    if (request.dry_run) {
      terminalStore.log("ok", "[ok] dry-run verification complete (0 issues)");
      return { mode: "dry_run", plan };
    }
    terminalStore.log("ok", "[ok] restore complete: 1453 written, 0 skipped");
    return {
      mode: "applied",
      plan,
      report: {
        files_written: 1453,
        files_skipped: 0,
        bytes_written: 5_910_000_000,
        apps: request.selection.apps ? { status: "done", detail: "5 packages requested" } : { status: "disabled" },
        wifi: request.selection.wifi ? { status: "done", detail: "3 of 3 profiles" } : { status: "disabled" },
        wallpaper: request.selection.wallpaper ? { status: "done", detail: "C:\\Users\\DemoUser\\Pictures\\Lemmigrate\\wallpaper.jpg" } : { status: "disabled" },
        wifi_failures: [],
        redirected_folders: [],
        file_failures: [],
      },
    };
  }

  const channel = new Channel<ProgressEvent>();
  channel.onmessage = onProgress;
  return invoke<RestoreOutcome>("start_restore", {
    request,
    onEvent: channel,
    onLog: createLogChannel(),
  });
}

export async function cancelOperation(): Promise<boolean> {
  terminalStore.log("warn", "[warn] cancellation requested by user");
  if (!isTauriRuntime()) {
    return true;
  }
  return invoke<boolean>("cancel_operation");
}

export async function relaunchAsAdmin(): Promise<void> {
  terminalStore.log("cmd", "$ powershell.exe -Command \"Start-Process -Verb RunAs\"");
  if (!isTauriRuntime()) {
    return;
  }
  await invoke<void>("relaunch_as_admin");
}

export async function scanLanPeers(timeoutMs = 2400): Promise<DiscoveredPeer[]> {
  if (!isTauriRuntime()) {
    terminalStore.log("info", "[lan] scanning local network via mDNS (_lemmigrate._tcp.local.)");
    await new Promise((r) => setTimeout(r, 450));
    terminalStore.log("ok", "[ok] LAN scan found 1 sender device(s)");
    return [
      {
        session_id: "a4f90c12",
        device_name: "LAPTOP-LAMA-ZIA",
        source_os: "Windows 11 (build 26200)",
        addresses: ["192.168.1.24"],
        port: 53120,
        archive_bytes: 3_840_000_000,
      },
    ];
  }
  return invoke<DiscoveredPeer[]>("scan_lan_peers", {
    timeoutMs,
    onLog: createLogChannel(),
  });
}

export async function startLanSend(
  request: LanSendRequest,
  onEvent: (event: LanSendEvent) => void,
): Promise<LanSendOutcome> {
  if (!isTauriRuntime()) {
    const cleaned = (request.pin ?? "").replace(/[\s-]/g, "");
    const demoPin = cleaned.length === 6 ? cleaned : "482910";
    terminalStore.log("info", "[lan] listening on port 53120 — waiting for receiver PIN");
    onEvent({
      kind: "ready",
      data: {
        session_id: "a4f90c12",
        pin: demoPin,
        bind_port: 53120,
        local_ips: ["192.168.1.24"],
        mdns_active: request.advertise_mdns,
        archive_bytes: 3_840_000_000,
        archive_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      },
    });
    onEvent({
      kind: "progress",
      data: {
        phase: "waiting_for_peer",
        items_done: 0,
        items_total: 1,
        bytes_done: 0,
        bytes_total: 3_840_000_000,
        current_item: "192.168.1.24:53120",
      },
    });
    await new Promise((r) => setTimeout(r, 900));
    onEvent({
      kind: "progress",
      data: {
        phase: "sending_archive",
        items_done: 0,
        items_total: 1,
        bytes_done: 1_920_000_000,
        bytes_total: 3_840_000_000,
        current_item: "192.168.1.38:60114",
      },
    });
    await new Promise((r) => setTimeout(r, 600));
    terminalStore.log("ok", "[ok] LAN transfer finished -> 192.168.1.38:60114");
    return {
      send_report: {
        peer_addr: "192.168.1.38:60114",
        archive_bytes: 3_840_000_000,
        bytes_streamed: 3_840_000_000,
        resumed_from_bytes: 0,
        archive_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
      },
      capture_report: null,
    };
  }

  const channel = new Channel<LanSendEvent>();
  channel.onmessage = onEvent;
  return invoke<LanSendOutcome>("start_lan_send", {
    request,
    onEvent: channel,
    onLog: createLogChannel(),
  });
}

export async function startLanReceive(
  request: LanReceiveRequest,
  onProgress: (event: ProgressEvent) => void,
): Promise<ReceiveReport> {
  if (!isTauriRuntime()) {
    const saved =
      request.output_path?.trim() || "C:\\Users\\DemoUser\\Downloads\\Lemmigrate-Transfer.lmg";
    terminalStore.log("info", `[lan] connecting to ${request.peer_addr} -> saving to ${saved}`);
    onProgress({
      phase: "receiving_archive",
      items_done: 0,
      items_total: 1,
      bytes_done: 2_100_000_000,
      bytes_total: 3_840_000_000,
      current_item: "LAPTOP-LAMA-ZIA (lemmigrate-lan-staging.lmg)",
    });
    await new Promise((r) => setTimeout(r, 800));
    terminalStore.log("ok", `[ok] received & verified ${saved}`);
    return {
      output_path: saved,
      source_device: "LAPTOP-LAMA-ZIA",
      source_os: "Windows 11 (build 26200)",
      archive_bytes: 3_840_000_000,
      bytes_received: 3_840_000_000,
      resumed_from_bytes: 0,
      archive_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    };
  }

  const channel = new Channel<ProgressEvent>();
  channel.onmessage = onProgress;
  return invoke<ReceiveReport>("start_lan_receive", {
    request,
    onEvent: channel,
    onLog: createLogChannel(),
  });
}

export async function pickSaveArchivePath(defaultName = "Lemmigrate-Backup.lmg"): Promise<string | null> {
  if (!isTauriRuntime()) {
    return `D:\\${defaultName}`;
  }
  const chosen = await save({
    defaultPath: defaultName,
    filters: [{ name: "Lemmigrate Archive (.lmg)", extensions: ["lmg"] }],
  });
  return chosen ?? null;
}

export async function pickOpenArchivePath(): Promise<string | null> {
  if (!isTauriRuntime()) {
    return "D:\\Lemmigrate-Backup.lmg";
  }
  const chosen = await open({
    multiple: false,
    directory: false,
    filters: [{ name: "Lemmigrate Archive (.lmg)", extensions: ["lmg"] }],
  });
  return typeof chosen === "string" ? chosen : null;
}

export async function pickFolderPath(): Promise<string | null> {
  if (!isTauriRuntime()) {
    return "D:\\Projects";
  }
  const chosen = await open({
    multiple: false,
    directory: true,
  });
  return typeof chosen === "string" ? chosen : null;
}
