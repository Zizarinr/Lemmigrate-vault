import { Channel } from "@tauri-apps/api/core";
import type { FontScale, TerminalLogEntry, TerminalLogKind } from "./types";

const TERMINAL_VISIBILITY_KEY = "lemmigrate.terminalVisible";
const TERMINAL_HEIGHT_KEY = "lemmigrate.terminalHeight";
const FONT_SCALE_KEY = "lemmigrate.fontScale";
const MAX_LOG_ENTRIES = 250;

export const MIN_TERMINAL_HEIGHT = 96;
export const MAX_TERMINAL_HEIGHT = 520;
const DEFAULT_TERMINAL_HEIGHT = 168;

export function clampTerminalHeight(px: number): number {
  const viewportCap =
    typeof window !== "undefined"
      ? Math.max(MIN_TERMINAL_HEIGHT, Math.floor(window.innerHeight * 0.68))
      : MAX_TERMINAL_HEIGHT;
  const ceiling = Math.min(MAX_TERMINAL_HEIGHT, viewportCap);
  return Math.min(ceiling, Math.max(MIN_TERMINAL_HEIGHT, Math.round(px)));
}

function readSavedTerminalVisible(): boolean {
  if (typeof window === "undefined") return false;
  try {
    return window.localStorage.getItem(TERMINAL_VISIBILITY_KEY) === "1";
  } catch {
    return false;
  }
}

function readSavedTerminalHeight(): number {
  if (typeof window === "undefined") return DEFAULT_TERMINAL_HEIGHT;
  try {
    const raw = Number(window.localStorage.getItem(TERMINAL_HEIGHT_KEY));
    if (Number.isFinite(raw) && raw >= MIN_TERMINAL_HEIGHT) {
      return clampTerminalHeight(raw);
    }
  } catch {
    // Fall back to default height.
  }
  return DEFAULT_TERMINAL_HEIGHT;
}

function readSavedFontScale(): FontScale {
  if (typeof window === "undefined") return "normal";
  try {
    return window.localStorage.getItem(FONT_SCALE_KEY) === "large" ? "large" : "normal";
  } catch {
    return "normal";
  }
}

class TerminalAndDisplayStore {
  entries = $state<TerminalLogEntry[]>([]);
  visible = $state<boolean>(readSavedTerminalVisible());
  height = $state<number>(readSavedTerminalHeight());
  fontScale = $state<FontScale>(readSavedFontScale());

  push(entry: TerminalLogEntry): void {
    const next = [...this.entries, entry];
    this.entries =
      next.length > MAX_LOG_ENTRIES ? next.slice(next.length - MAX_LOG_ENTRIES) : next;
  }

  log(kind: TerminalLogKind, message: string): void {
    this.push({
      timestamp_ms: Date.now(),
      kind,
      message,
    });
  }

  clear(): void {
    this.entries = [];
  }

  setVisible(next: boolean): void {
    this.visible = next;
    if (typeof window === "undefined") return;
    try {
      window.localStorage.setItem(TERMINAL_VISIBILITY_KEY, next ? "1" : "0");
    } catch {
      // Ignore storage restrictions.
    }
  }

  toggleVisible(): void {
    this.setVisible(!this.visible);
  }

  setHeight(px: number, persist = true): void {
    const clamped = clampTerminalHeight(px);
    this.height = clamped;
    if (!persist || typeof window === "undefined") return;
    try {
      window.localStorage.setItem(TERMINAL_HEIGHT_KEY, String(clamped));
    } catch {
      // Ignore storage restrictions.
    }
  }

  setFontScale(next: FontScale): void {
    this.fontScale = next;
    applyFontScale(next);
  }
}

export const terminalStore = new TerminalAndDisplayStore();

export function applyFontScale(scale: FontScale): void {
  if (typeof document === "undefined") return;
  document.documentElement.style.fontSize = scale === "large" ? "112.5%" : "100%";
  try {
    window.localStorage.setItem(FONT_SCALE_KEY, scale);
  } catch {
    // Ignore storage restrictions.
  }
}

export function createLogChannel(): Channel<TerminalLogEntry> {
  const channel = new Channel<TerminalLogEntry>();
  channel.onmessage = (entry) => {
    terminalStore.push(entry);
  };
  return channel;
}
