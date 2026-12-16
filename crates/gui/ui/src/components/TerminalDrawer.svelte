<script lang="ts">
  import type { Copy } from "../lib/i18n";
  import { MAX_TERMINAL_HEIGHT, MIN_TERMINAL_HEIGHT } from "../lib/terminal.svelte";
  import type { TerminalLogEntry, TerminalLogKind } from "../lib/types";

  interface Props {
    copy: Copy;
    entries: TerminalLogEntry[];
    height: number;
    onResize: (nextHeight: number, persist: boolean) => void;
    onClear: () => void;
    onHide: () => void;
  }

  let { copy, entries, height, onResize, onClear, onHide }: Props = $props();
  let scrollEl: HTMLDivElement | undefined = $state();
  let dragging = $state(false);
  let dragStartY = 0;
  let dragStartHeight = 0;

  $effect(() => {
    // Auto-scroll whenever a new command line arrives.
    const count = entries.length;
    if (count > 0 && scrollEl) {
      scrollEl.scrollTop = scrollEl.scrollHeight;
    }
  });

  function startDrag(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    const target = event.currentTarget as HTMLElement;
    target.setPointerCapture(event.pointerId);
    dragging = true;
    dragStartY = event.clientY;
    dragStartHeight = height;
  }

  function moveDrag(event: PointerEvent) {
    if (!dragging) return;
    const deltaY = dragStartY - event.clientY;
    onResize(dragStartHeight + deltaY, false);
  }

  function endDrag(event: PointerEvent) {
    if (!dragging) return;
    const target = event.currentTarget as HTMLElement;
    if (target.hasPointerCapture(event.pointerId)) {
      target.releasePointerCapture(event.pointerId);
    }
    dragging = false;
    onResize(height, true);
  }

  function handleHandleKeydown(event: KeyboardEvent) {
    const step = event.shiftKey ? 48 : 24;
    if (event.key === "ArrowUp") {
      event.preventDefault();
      onResize(height + step, true);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      onResize(height - step, true);
    } else if (event.key === "Home") {
      event.preventDefault();
      onResize(MIN_TERMINAL_HEIGHT, true);
    } else if (event.key === "End") {
      event.preventDefault();
      onResize(MAX_TERMINAL_HEIGHT, true);
    }
  }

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
  class="sticky bottom-0 z-30 bg-[#0B131B] text-[#E6EDF3] shadow-lg {dragging
    ? 'select-none'
    : ''}"
>
  <!-- Interactive Top Drag Handle (Mouse, Touch & Keyboard ArrowUp/ArrowDown) -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    role="separator"
    tabindex="0"
    aria-orientation="horizontal"
    aria-label={copy.a11y.terminalResize}
    aria-valuemin={MIN_TERMINAL_HEIGHT}
    aria-valuemax={MAX_TERMINAL_HEIGHT}
    aria-valuenow={height}
    title={copy.a11y.terminalResize}
    onpointerdown={startDrag}
    onpointermove={moveDrag}
    onpointerup={endDrag}
    onpointercancel={endDrag}
    onkeydown={handleHandleKeydown}
    class="group flex h-2.5 w-full cursor-ns-resize touch-none items-center justify-center border-t-2 transition-colors {dragging
      ? 'border-[#8CD488] bg-[#162836]'
      : 'border-[#4FA860] bg-[#0F1B26] hover:border-[#8CD488] hover:bg-[#162836]'}"
  >
    <span
      aria-hidden="true"
      class="h-1 w-10 rounded-full transition-colors {dragging
        ? 'bg-[#8CD488]'
        : 'bg-[#4FA860]/70 group-hover:bg-[#8CD488]'}"
    ></span>
  </div>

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
    style="height: {height}px"
    class="font-telemetry mx-auto max-w-4xl overflow-y-auto px-4 py-2.5 text-xs leading-relaxed sm:px-6"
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
