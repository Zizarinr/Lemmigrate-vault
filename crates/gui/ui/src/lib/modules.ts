/**
 * Declarative Registry for Operation Modes and System Migration Modules.
 *
 * Adding a new operation mode (such as Phase 3 Direct LAN Transfer) or a new
 * system migration module (such as VS Code extensions or Windows Terminal
 * config) requires registering one descriptor object here — the Welcome screen,
 * Backup checklist, Restore checklist, live byte estimator, and Summary report
 * render registered entries automatically.
 */

import { humanBytes } from "./format";
import type { Copy } from "./i18n";
import type {
  ArchiveSummary,
  CaptureReport,
  ModuleId,
  RestorePlan,
  RestoreReport,
  Selection,
  SourceEstimate,
  StepStatus,
  WizardMode,
} from "./types";

export interface OperationModeSpec {
  id: WizardMode;
  code: string;
  tag: string;
  accent: "green" | "blue";
  title: (copy: Copy) => string;
  description: (copy: Copy) => string;
  cta: (copy: Copy) => string;
}

export const OPERATION_MODES: readonly OperationModeSpec[] = [
  {
    id: "backup",
    code: "OP.01",
    tag: "SOURCE_CAPTURE // .LMG",
    accent: "green",
    title: (c) => c.welcome.backupTitle,
    description: (c) => c.welcome.backupDesc,
    cta: (c) => c.welcome.backupAction,
  },
  {
    id: "restore",
    code: "OP.02",
    tag: "TARGET_RESTORE // SHA-256",
    accent: "blue",
    title: (c) => c.welcome.restoreTitle,
    description: (c) => c.welcome.restoreDesc,
    cta: (c) => c.welcome.restoreAction,
  },
];

export interface SystemModulePlugin {
  id: ModuleId;
  code: string;
  requiresAdminOnRestore: boolean;
  isAvailableOnSource: (estimate: SourceEstimate | null) => boolean;
  defaultSelectedOnSource: (estimate: SourceEstimate) => boolean;
  backupTitle: (copy: Copy) => string;
  backupSubtitle: (copy: Copy, estimate: SourceEstimate | null) => string;
  backupMetric: (estimate: SourceEstimate | null) => string | null;
  backupBytes: (estimate: SourceEstimate | null) => number;
  backupWarning: (copy: Copy, selected: boolean) => string | null;
  isPresentInArchive: (summary: ArchiveSummary) => boolean;
  restoreLabel: (copy: Copy, summary: ArchiveSummary) => string;
  summaryTitle: (copy: Copy) => string;
  captureStatus: (report: CaptureReport) => StepStatus;
  restoreStatus: (report: RestoreReport) => StepStatus;
  dryRunDetail: (plan: RestorePlan) => string;
}

export const SYSTEM_MODULES: readonly SystemModulePlugin[] = [
  {
    id: "apps",
    code: "MOD.01",
    requiresAdminOnRestore: true,
    isAvailableOnSource: (est) => (est ? est.winget_available : true),
    defaultSelectedOnSource: (est) => est.winget_available,
    backupTitle: (c) => c.backup.appsLabel,
    backupSubtitle: (c, est) =>
      est?.winget_available ? c.backup.appsAvailable : c.backup.appsUnavailable,
    backupMetric: () => "WINGET",
    backupBytes: () => 0,
    backupWarning: () => null,
    isPresentInArchive: (sum) => sum.manifest.apps_included,
    restoreLabel: (c, sum) =>
      sum.manifest.apps_included
        ? c.restore.appsToInstall(sum.packages.length)
        : `${c.summary.appsRow} (${c.restore.notInArchive})`,
    summaryTitle: (c) => c.summary.appsRow,
    captureStatus: (rep) => rep.apps,
    restoreStatus: (rep) => rep.apps,
    dryRunDetail: (plan) => `${plan.packages.length}`,
  },
  {
    id: "wifi",
    code: "MOD.02",
    requiresAdminOnRestore: true,
    isAvailableOnSource: () => true,
    defaultSelectedOnSource: (est) => est.wifi_profiles.length > 0,
    backupTitle: (c) => c.backup.wifiLabel,
    backupSubtitle: (c, est) => {
      const list = est?.wifi_profiles ?? [];
      const countText = c.backup.wifiProfilesCount(list.length);
      if (list.length === 0) return countText;
      const preview = list.slice(0, 4).join(", ") + (list.length > 4 ? "…" : "");
      return `${countText} — ${preview}`;
    },
    backupMetric: (est) => (est ? `${est.wifi_profiles.length} SSID` : null),
    backupBytes: () => 0,
    backupWarning: (c, selected) => (selected ? c.backup.wifiNote : null),
    isPresentInArchive: (sum) => sum.manifest.wifi_included,
    restoreLabel: (c, sum) =>
      sum.manifest.wifi_included
        ? c.restore.wifiToImport(sum.wifi_profile_count)
        : `${c.summary.wifiRow} (${c.restore.notInArchive})`,
    summaryTitle: (c) => c.summary.wifiRow,
    captureStatus: (rep) => rep.wifi,
    restoreStatus: (rep) => rep.wifi,
    dryRunDetail: (plan) => `${plan.wifi_profiles.length}`,
  },
  {
    id: "wallpaper",
    code: "MOD.03",
    requiresAdminOnRestore: false,
    isAvailableOnSource: (est) => (est ? est.wallpaper_path !== null : true),
    defaultSelectedOnSource: (est) => est.wallpaper_path !== null,
    backupTitle: (c) => c.backup.wallpaperLabel,
    backupSubtitle: (c, est) => est?.wallpaper_path ?? c.backup.wallpaperNone,
    backupMetric: (est) =>
      est && est.wallpaper_bytes > 0 ? humanBytes(est.wallpaper_bytes) : null,
    backupBytes: (est) => est?.wallpaper_bytes ?? 0,
    backupWarning: () => null,
    isPresentInArchive: (sum) => sum.wallpaper_entry !== null,
    restoreLabel: (c, sum) =>
      `${c.summary.wallpaperRow} (${
        sum.wallpaper_entry ? c.restore.wallpaperIncluded : c.restore.notInArchive
      })`,
    summaryTitle: (c) => c.summary.wallpaperRow,
    captureStatus: (rep) => rep.wallpaper,
    restoreStatus: (rep) => rep.wallpaper,
    dryRunDetail: (plan) => plan.wallpaper ?? "—",
  },
];

export function createSelection(initial = true): Selection {
  return {
    apps: initial,
    wifi: initial,
    wallpaper: initial,
  };
}

export function defaultSelectionForEstimate(estimate: SourceEstimate): Selection {
  const selection = createSelection(false);
  for (const mod of SYSTEM_MODULES) {
    selection[mod.id] = mod.defaultSelectedOnSource(estimate);
  }
  return selection;
}

export function defaultSelectionForArchive(summary: ArchiveSummary): Selection {
  const selection = createSelection(false);
  for (const mod of SYSTEM_MODULES) {
    selection[mod.id] = mod.isPresentInArchive(summary);
  }
  return selection;
}

export function hasAnySelectedModule(selection: Selection): boolean {
  return SYSTEM_MODULES.some((mod) => selection[mod.id]);
}

export function selectionRequiresAdmin(selection: Selection): boolean {
  return SYSTEM_MODULES.some((mod) => mod.requiresAdminOnRestore && selection[mod.id]);
}

export function selectionEstimatedBytes(
  selection: Selection,
  estimate: SourceEstimate | null,
): number {
  let bytes = 0;
  for (const mod of SYSTEM_MODULES) {
    if (selection[mod.id]) {
      bytes += mod.backupBytes(estimate);
    }
  }
  return bytes;
}
