<script lang="ts">
  import { onMount } from "svelte";
  import { humanBytes, progressPercentage } from "../lib/format";
  import type { Copy } from "../lib/i18n";
  import type { ProgressEvent, WizardMode } from "../lib/types";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    mode: WizardMode;
    isDryRun: boolean;
    event: ProgressEvent | null;
    cancelling: boolean;
    onCancel: () => void;
  }

  let { copy, mode, isDryRun, event, cancelling, onCancel }: Props = $props();
  let headingEl: HTMLHeadingElement | undefined = $state();

  onMount(() => {
    headingEl?.focus();
  });

  let heading = $derived(
    mode === "backup"
      ? copy.progress.backupHeading
      : isDryRun
        ? copy.progress.dryRunHeading
        : copy.progress.restoreHeading,
  );

  let phaseText = $derived(
    event ? copy.progress.phases[event.phase] : copy.progress.preparing,
  );

  let phaseCode = $derived(event ? event.phase.toUpperCase() : "INITIALIZING");

  let percentage = $derived(progressPercentage(event));

  let valueText = $derived.by(() => {
    if (!event) return copy.progress.preparing;
    const parts: string[] = [phaseText];
    if (percentage !== null) {
      parts.push(`${percentage}%`);
    }
    if (event.items_total && event.items_total > 0) {
      parts.push(`${event.items_done} / ${event.items_total}`);
    }
    return parts.join(" — ");
  });
</script>

<section
  aria-labelledby="progress-heading"
  aria-busy="true"
  class="mx-auto max-w-2xl space-y-5"
>
  <div class="space-y-1">
    <div class="font-telemetry text-[11px] font-bold tracking-widest text-[var(--lmg-blue)]">
      OPS.LIVE // ACTIVE STREAMING TELEMETRY
    </div>
    <h1
      id="progress-heading"
      bind:this={headingEl}
      tabindex="-1"
      class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none"
    >
      {heading}
    </h1>
    <p class="text-sm text-[var(--lmg-ink-muted)]">
      {copy.progress.lead}
    </p>
  </div>

  <!-- Polite phase announcer (announces phase transitions without flooding screen readers) -->
  <div aria-live="polite" class="sr-only">
    {phaseText}
  </div>

  <TechPanel
    code="OPS.STREAM"
    title={phaseText}
    accent={mode === "backup" ? "green" : "blue"}
  >
    {#snippet headerRight()}
      <StatusPill label={phaseCode} tone={mode === "backup" ? "green" : "blue"} />
    {/snippet}

    <div class="space-y-4">
      <div class="flex items-end justify-between gap-3">
        <span class="font-telemetry text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
          PIPELINE PROGRESS
        </span>
        <span class="font-display text-4xl tracking-wider text-[var(--lmg-ink)]">
          {#if percentage !== null}
            {percentage}%
          {:else}
            ···
          {/if}
        </span>
      </div>

      <!-- Accessible Swiss Precision Progress Bar -->
      <div
        role="progressbar"
        aria-label={heading}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percentage ?? undefined}
        aria-valuetext={valueText}
        class="h-4 w-full overflow-hidden rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
      >
        {#if percentage !== null}
          <div
            class="h-full transition-all duration-200 {mode === 'backup'
              ? 'bg-[#4FA860]'
              : 'bg-[#0078D4]'}"
            style="width: {percentage}%"
          ></div>
        {:else}
          <div
            class="h-full w-1/3 animate-pulse {mode === 'backup'
              ? 'bg-[#4FA860]'
              : 'bg-[#0078D4]'}"
          ></div>
        {/if}
      </div>

      <!-- Telemetry Counters -->
      <div class="font-telemetry flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--lmg-ink-muted)]">
        <span>
          {#if event?.items_total && event.items_total > 0}
            ITEMS: {event.items_done.toLocaleString()} / {event.items_total.toLocaleString()}
          {:else if event && event.items_done > 0}
            ITEMS: {event.items_done.toLocaleString()}
          {:else}
            ITEMS: —
          {/if}
        </span>

        <span>
          {#if event?.bytes_total && event.bytes_total > 0}
            DATA: {humanBytes(event.bytes_done)} / {humanBytes(event.bytes_total)}
          {:else if event && event.bytes_done > 0}
            DATA: {humanBytes(event.bytes_done)}
          {:else}
            DATA: —
          {/if}
        </span>
      </div>

      {#if event?.current_item}
        <div class="lmg-panel-muted rounded-xs px-3.5 py-2.5 text-xs">
          <span class="font-telemetry block text-[10px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
            {copy.progress.currentItem}
          </span>
          <code class="font-telemetry mt-0.5 block break-all text-[var(--lmg-ink)]">
            {event.current_item}
          </code>
        </div>
      {/if}
    </div>
  </TechPanel>

  <div class="flex justify-end">
    <button
      type="button"
      onclick={onCancel}
      disabled={cancelling}
      class="font-display min-h-11 cursor-pointer rounded-xs border border-[#E53935] bg-[var(--lmg-surface)] px-5 py-2.5 text-base tracking-wider text-[var(--lmg-red)] transition-colors hover:bg-[var(--lmg-red-surface)] disabled:cursor-not-allowed disabled:opacity-50"
    >
      {cancelling ? copy.progress.cancelling : copy.progress.cancel}
    </button>
  </div>
</section>
