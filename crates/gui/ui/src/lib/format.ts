import type { ProgressEvent, StepStatus } from "./types";

const UNITS = ["B", "KiB", "MiB", "GiB", "TiB"] as const;

export function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < UNITS.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return unitIndex === 0
    ? `${Math.round(value)} B`
    : `${value.toFixed(1)} ${UNITS[unitIndex]}`;
}

export function progressPercentage(event: ProgressEvent | null): number | null {
  if (!event) return null;
  if (event.phase === "completed") return 100;

  if (event.bytes_total && event.bytes_total > 0) {
    return Math.min(100, Math.max(0, Math.round((event.bytes_done / event.bytes_total) * 100)));
  }
  if (event.items_total && event.items_total > 0) {
    return Math.min(100, Math.max(0, Math.round((event.items_done / event.items_total) * 100)));
  }
  return null;
}

export function formatStepStatus(
  status: StepStatus,
  labels: { skippedPrefix: string; disabled: string },
): string {
  switch (status.status) {
    case "done":
      return status.detail;
    case "skipped":
      return `${labels.skippedPrefix} — ${status.detail}`;
    case "disabled":
      return labels.disabled;
  }
}

export function formatIsoDate(iso: string, locale: "id" | "en"): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return new Intl.DateTimeFormat(locale === "id" ? "id-ID" : "en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(date);
}
