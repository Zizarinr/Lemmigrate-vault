/**
 * Declarative Registry for Operation Modes and System Migration Modules.
 *
 * Adding a new operation mode or system migration module requires registering
 * one descriptor object here — the Welcome screen, Backup checklist, Restore
 * checklist, live byte estimator, and Summary report render registered entries
 * automatically.
 */

import { humanBytes } from "./format";
import type { Copy } from "./i18n";
import type {
  ArchiveSummary,
  CaptureReport,
  EnvironmentInfo,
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
  context: (copy: Copy) => string;
  title: (copy: Copy) => string;
  description: (copy: Copy) => string;
  cta: (copy: Copy) => string;
}

export const OPERATION_MODES: readonly OperationModeSpec[] = [
  {
    id: "backup",
    context: (c) => c.welcome.backupContext,
    title: (c) => c.welcome.backupTitle,
    description: (c) => c.welcome.backupDesc,
    cta: (c) => c.welcome.backupAction,
  },
  {
    id: "restore",
    context: (c) => c.welcome.restoreContext,
    title: (c) => c.welcome.restoreTitle,
    description: (c) => c.welcome.restoreDesc,
    cta: (c) => c.welcome.restoreAction,
  },
  {
    id: "lan",
    context: (c) => c.welcome.lanContext,
    title: (c) => c.welcome.lanTitle,
    description: (c) => c.welcome.lanDesc,
    cta: (c) => c.welcome.lanAction,
  },
];

export interface SystemModulePlugin {
  id: ModuleId;
  requiresAdminOnRestore: boolean;
  isAvailableOnSource: (estimate: SourceEstimate | null) => boolean;
  defaultSelectedOnSource: (estimate: SourceEstimate) => boolean;
  backupTitle: (copy: Copy) => string;
  backupSubtitle: (copy: Copy, estimate: SourceEstimate | null) => string;
  backupMetric: (copy: Copy, estimate: SourceEstimate | null) => string | null;
  backupBytes: (estimate: SourceEstimate | null) => number;
  backupWarning: (copy: Copy, selected: boolean) => string | null;
  isPresentInArchive: (summary: ArchiveSummary) => boolean;
  isAvailableOnTarget: (env: EnvironmentInfo | null) => boolean;
  targetUnavailableNote: (copy: Copy) => string;
  restoreLabel: (copy: Copy, summary: ArchiveSummary) => string;
  summaryTitle: (copy: Copy) => string;
  captureStatus: (report: CaptureReport) => StepStatus;
  restoreStatus: (report: RestoreReport) => StepStatus;
  dryRunDetail: (plan: RestorePlan) => string;
}

export const SYSTEM_MODULES: readonly SystemModulePlugin[] = [
  {
    id: "apps",
    requiresAdminOnRestore: true,
    isAvailableOnSource: (est) => (est ? est.winget_available : true),
    defaultSelectedOnSource: (est) => est.winget_available,
    backupTitle: (c) => c.backup.appsLabel,
    backupSubtitle: (c, est) =>
      est?.winget_available ? c.backup.appsAvailable : c.backup.appsUnavailable,
    backupMetric: () => null,
    backupBytes: () => 0,
    backupWarning: () => null,
    isPresentInArchive: (sum) => sum.manifest.apps_included,
    isAvailableOnTarget: (env) => (env ? env.winget_available : true),
    targetUnavailableNote: (c) => c.backup.appsUnavailable,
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
    requiresAdminOnRestore: true,
    isAvailableOnSource: (est) => (est ? est.wifi_available : true),
    defaultSelectedOnSource: (est) => est.wifi_available && est.wifi_profiles.length > 0,
    backupTitle: (c) => c.backup.wifiLabel,
    backupSubtitle: (c, est) => {
      if (est && !est.wifi_available) return c.backup.wifiUnavailable;
      const list = est?.wifi_profiles ?? [];
      const countText = c.backup.wifiProfilesCount(list.length);
      if (list.length === 0) return countText;
      const preview = list.slice(0, 4).join(", ") + (list.length > 4 ? "…" : "");
      return `${countText} — ${preview}`;
    },
    backupMetric: (_c, est) =>
      est && est.wifi_available ? `${est.wifi_profiles.length}` : null,
    backupBytes: () => 0,
    backupWarning: (c, selected) => (selected ? c.backup.wifiNote : null),
    isPresentInArchive: (sum) => sum.manifest.wifi_included,
    isAvailableOnTarget: (env) => (env ? env.wifi_available : true),
    targetUnavailableNote: (c) => c.backup.wifiUnavailable,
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
    requiresAdminOnRestore: false,
    isAvailableOnSource: (est) => (est ? est.wallpaper_path !== null : true),
    defaultSelectedOnSource: (est) => est.wallpaper_path !== null,
    backupTitle: (c) => c.backup.wallpaperLabel,
    backupSubtitle: (c, est) =>
      est?.wallpaper_path ? c.restore.wallpaperIncluded : c.backup.wallpaperNone,
    backupMetric: (_c, est) =>
      est && est.wallpaper_bytes > 0 ? humanBytes(est.wallpaper_bytes) : null,
    backupBytes: (est) => est?.wallpaper_bytes ?? 0,
    backupWarning: () => null,
    isPresentInArchive: (sum) => sum.wallpaper_entry !== null,
    isAvailableOnTarget: () => true,
    targetUnavailableNote: () => "",
    restoreLabel: (c, sum) =>
      `${c.summary.wallpaperRow} (${
        sum.wallpaper_entry ? c.restore.wallpaperIncluded : c.restore.notInArchive
      })`,
    summaryTitle: (c) => c.summary.wallpaperRow,
    captureStatus: (rep) => rep.wallpaper,
    restoreStatus: (rep) => rep.wallpaper,
    dryRunDetail: (plan) => (plan.wallpaper ? "✓" : "—"),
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

export function defaultSelectionForArchive(
  summary: ArchiveSummary,
  env: EnvironmentInfo | null = null,
): Selection {
  const selection = createSelection(false);
  for (const mod of SYSTEM_MODULES) {
    selection[mod.id] = mod.isPresentInArchive(summary) && mod.isAvailableOnTarget(env);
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
