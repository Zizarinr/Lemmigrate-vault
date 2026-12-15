/**
 * Exact 1:1 TypeScript definitions mirroring `lemmigrate-core` & `lemmigrate-gui` Serde types.
 */

export type ModuleId = "apps" | "wifi" | "wallpaper";

export interface ModuleDescriptor {
  id: ModuleId;
  code: string;
  archive_prefix: string;
  requires_admin_on_restore: boolean;
  contains_sensitive_data: boolean;
}

export type Selection = Record<ModuleId, boolean>;

export type StepStatus =
  | { status: "done"; detail: string }
  | { status: "skipped"; detail: string }
  | { status: "disabled" };

export interface ErrorInfo {
  code: string;
  message: string;
  detail: string;
}

export interface EnvironmentInfo {
  user_profile: string;
  source_os: string;
  is_elevated: boolean;
  winget_available: boolean;
  wifi_available: boolean;
  default_folders: string[];
  modules: ModuleDescriptor[];
}

export interface FolderEstimate {
  name: string;
  path: string;
  exists: boolean;
  files: number;
  bytes: number;
  skipped: number;
}

export interface SourceEstimate {
  source_os: string;
  is_elevated: boolean;
  winget_available: boolean;
  wifi_available: boolean;
  wifi_profiles: string[];
  wallpaper_path: string | null;
  wallpaper_bytes: number;
  folders: FolderEstimate[];
  total_files: number;
  total_bytes: number;
}

export interface SkippedFile {
  source: string;
  reason: string;
}

export interface PackSummary {
  files: number;
  uncompressed_bytes: number;
  archive_bytes: number;
  skipped: string[];
}

export interface CaptureReport {
  archive_path: string;
  source_os: string;
  apps: StepStatus;
  wifi: StepStatus;
  wallpaper: StepStatus;
  files: number;
  file_bytes: number;
  skipped: SkippedFile[];
  pack: PackSummary;
}

export interface FileEntry {
  relative_path: string;
  sha256: string;
}

export interface Manifest {
  schema_version: string;
  created_at: string;
  source_os: string;
  apps_included: boolean;
  wifi_included: boolean;
  files: FileEntry[];
}

export interface FolderSummary {
  name: string;
  file_count: number;
}

export interface ArchiveSummary {
  archive_bytes: number;
  manifest: Manifest;
  packages: string[];
  wifi_profile_count: number;
  wallpaper_entry: string | null;
  user_file_count: number;
  folders: FolderSummary[];
}

export type FileAction = "create" | "overwrite" | "skip_existing";

export interface PlannedFile {
  archive_path: string;
  destination: string;
  action: FileAction;
}

export type IssueKind =
  | { type: "missing" }
  | { type: "digest_mismatch"; expected: string; actual: string };

export interface VerificationIssue {
  relative_path: string;
  kind: IssueKind;
}

export interface FolderRedirect {
  folder: string;
  original_target: string;
  fallback_target: string;
  reason: string;
}

export interface RestorePlan {
  manifest: Manifest;
  files: PlannedFile[];
  packages: string[];
  wifi_profiles: string[];
  wallpaper: string | null;
  issues: VerificationIssue[];
  redirected_folders: FolderRedirect[];
}

export interface RestoreReport {
  files_written: number;
  files_skipped: number;
  bytes_written: number;
  apps: StepStatus;
  wifi: StepStatus;
  wallpaper: StepStatus;
  wifi_failures: string[];
  redirected_folders: FolderRedirect[];
  file_failures: SkippedFile[];
}

export type RestoreOutcome =
  | { mode: "dry_run"; plan: RestorePlan }
  | { mode: "applied"; plan: RestorePlan; report: RestoreReport };

export interface CaptureRequest {
  archive_path: string;
  directories: string[];
  selection: Selection;
}

export interface RestoreRequest {
  archive_path: string;
  destination: string | null;
  overwrite: boolean;
  dry_run: boolean;
  selection: Selection;
}

export type ProgressPhase =
  | "estimating"
  | "exporting_apps"
  | "exporting_wifi"
  | "capturing_wallpaper"
  | "scanning_files"
  | "packing_archive"
  | "extracting_archive"
  | "verifying_checksums"
  | "restoring_files"
  | "restoring_wifi"
  | "restoring_wallpaper"
  | "restoring_apps"
  | "waiting_for_peer"
  | "sending_archive"
  | "receiving_archive"
  | "completed";

export interface DiscoveredPeer {
  session_id: string;
  device_name: string;
  source_os: string;
  addresses: string[];
  port: number;
  archive_bytes: number;
}

export interface SenderReady {
  session_id: string;
  pin: string;
  bind_port: number;
  local_ips: string[];
  mdns_active: boolean;
  archive_bytes: number;
  archive_sha256: string;
}

export interface SendReport {
  peer_addr: string;
  archive_bytes: number;
  bytes_streamed: number;
  resumed_from_bytes: number;
  archive_sha256: string;
}

export interface ReceiveReport {
  output_path: string;
  source_device: string;
  source_os: string;
  archive_bytes: number;
  bytes_received: number;
  resumed_from_bytes: number;
  archive_sha256: string;
}

export interface LanSendRequest {
  existing_archive_path: string | null;
  directories: string[];
  selection: Selection;
  pin: string | null;
  advertise_mdns: boolean;
}

export type LanSendEvent =
  | { kind: "progress"; data: ProgressEvent }
  | { kind: "ready"; data: SenderReady };

export interface LanSendOutcome {
  send_report: SendReport;
  capture_report: CaptureReport | null;
}

export interface LanReceiveRequest {
  peer_addr: string;
  pin: string;
  output_path: string | null;
}

export interface ProgressEvent {
  phase: ProgressPhase;
  items_done: number;
  items_total: number | null;
  bytes_done: number;
  bytes_total: number | null;
  current_item: string | null;
}

export type WizardMode = "backup" | "restore" | "lan";
export type LanRole = "send" | "receive";
export type WizardStep = "welcome" | "setup" | "progress" | "summary";

export type TerminalLogKind = "cmd" | "info" | "ok" | "warn" | "err";

export interface TerminalLogEntry {
  timestamp_ms: number;
  kind: TerminalLogKind;
  message: string;
}

export type FontScale = "normal" | "large";
