<script lang="ts">
  import type { Copy } from "../lib/i18n";
  import type { TerminalLogEntry, TerminalLogKind } from "../lib/types";

  interface Props {
    copy: Copy;
    entries: TerminalLogEntry[];
    onClear: () => void;
    onHide: () => void;
  }

  let { copy, entries, onClear, onHide }: Props = $props();
  let scrollEl: HTMLDivElement | undefined = $state();

  $effect(() => {
    // Auto-scroll whenever a new command line arrives.
    const count = entries.length;
    if (count > 0 && scrollEl) {
      scrollEl.scrollTop = scrollEl.scrollHeight;
    }
  });

  function formatTime(ms: number): string {
    try {
      return new Date(ms).toLocaleTimeString([], {
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
        hour12: false,
      });
    } catch {
      return "";
    }
  }

  const lineStyles: Record<TerminalLogKind, string> = {
    cmd: "text-[#8CD488]",
    info: "text-[#7CC4FA]",
    ok: "text-[#4FA860] font-semibold",
    warn: "text-amber-300",
    err: "text-[#FF5C58] font-semibold",
  };
</script>

<aside
  aria-label={copy.a11y.terminalHeader}
  class="sticky bottom-0 z-30 border-t-2 border-[#4FA860] bg-[#0B131B] text-[#E6EDF3] shadow-lg"
>
  <div
    class="mx-auto flex max-w-4xl items-center justify-between gap-2 border-b border-[#1E3142] px-4 py-1.5 sm:px-6"
  >
    <div class="flex items-center gap-2">
      <span
        aria-hidden="true"
        class="font-telemetry rounded-xs bg-[#4FA860] px-1.5 py-0.5 text-[11px] font-bold text-[#1A2D3C]"
      >
        &gt;_
      </span>
      <span class="font-display text-sm tracking-wider text-[#F7F9F6]">
        {copy.a11y.terminalHeader}
      </span>
      <span class="font-telemetry text-[11px] text-[#8FA6B8]">
        ({entries.length})
      </span>
    </div>

    <div class="flex items-center gap-2">
      <button
        type="button"
        onclick={onClear}
        disabled={entries.length === 0}
        class="min-h-7 cursor-pointer rounded-xs border border-[#2C465B] px-2.5 py-0.5 text-xs font-medium text-[#C5D4E0] transition-colors hover:bg-[#1A2D3C] disabled:cursor-not-allowed disabled:opacity-45"
      >
        {copy.a11y.terminalClear}
      </button>
      <button
        type="button"
        onclick={onHide}
        class="min-h-7 cursor-pointer rounded-xs border border-[#2C465B] bg-[#1A2D3C] px-2.5 py-0.5 text-xs font-semibold text-[#F7F9F6] transition-colors hover:bg-[#264055]"
      >
        {copy.a11y.terminalHide}
      </button>
    </div>
  </div>

  <div
    bind:this={scrollEl}
    role="log"
    aria-live="off"
    class="font-telemetry mx-auto max-h-40 max-w-4xl overflow-y-auto px-4 py-2.5 text-xs leading-relaxed sm:px-6"
  >
    {#if entries.length === 0}
      <p class="text-[#8FA6B8]">{copy.a11y.terminalEmpty}</p>
    {:else}
      <ul class="space-y-1">
        {#each entries as entry, idx (idx)}
          <li class="flex gap-2.5 break-all">
            <span class="shrink-0 select-none text-[#6C8497]">
              {formatTime(entry.timestamp_ms)}
            </span>
            <span class={lineStyles[entry.kind]}>
              {entry.message}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</aside>
