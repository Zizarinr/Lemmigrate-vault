<script lang="ts">
  import { onMount } from "svelte";
  import { humanBytes, progressPercentage } from "../lib/format";
  import type { Copy } from "../lib/i18n";
  import type { LanRole, ProgressEvent, SenderReady, WizardMode } from "../lib/types";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    mode: WizardMode;
    lanRole?: LanRole;
    senderReady?: SenderReady | null;
    isDryRun: boolean;
    event: ProgressEvent | null;
    cancelling: boolean;
    onCancel: () => void;
  }

  let {
    copy,
    mode,
    lanRole = "send",
    senderReady = null,
    isDryRun,
    event,
    cancelling,
    onCancel,
  }: Props = $props();
  let headingEl: HTMLHeadingElement | undefined = $state();
  let confirmingCancel = $state(false);

  onMount(() => {
    headingEl?.focus();
  });

  let heading = $derived(
    mode === "backup"
      ? copy.progress.backupHeading
      : mode === "lan"
        ? lanRole === "send"
          ? copy.progress.lanSendHeading
          : copy.progress.lanReceiveHeading
        : isDryRun
          ? copy.progress.dryRunHeading
          : copy.progress.restoreHeading,
  );

  let formattedPin = $derived(
    senderReady
      ? senderReady.pin.length === 6
        ? `${senderReady.pin.slice(0, 3)} - ${senderReady.pin.slice(3)}`
        : senderReady.pin
      : null,
  );

  let phaseText = $derived(
    event ? copy.progress.phases[event.phase] : copy.progress.preparing,
  );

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

  <!-- Polite phase announcer -->
  <div aria-live="polite" class="sr-only">
    {phaseText}
  </div>

  {#if senderReady && formattedPin}
    <div aria-live="polite">
      <TechPanel title={copy.progress.pinPanelTitle} accent="green">
        {#snippet headerRight()}
          <StatusPill
            label={senderReady.mdns_active
              ? copy.progress.mdnsActiveBadge
              : copy.progress.mdnsFallbackBadge}
            tone={senderReady.mdns_active ? "green" : "amber"}
          />
        {/snippet}

        <div class="space-y-3 text-center">
          <div class="lmg-panel-muted rounded-xs border-2 border-[#4FA860] px-4 py-4">
            <span class="font-display block text-5xl tracking-[0.22em] text-[var(--lmg-ink)]">
              {formattedPin}
            </span>
          </div>

          <p class="text-xs leading-relaxed text-[var(--lmg-ink-muted)]">
            {copy.progress.pinPanelHint}
          </p>

          {#if senderReady.local_ips.length > 0}
            <div
              class="lmg-panel-muted flex flex-wrap items-center justify-between gap-2 rounded-xs px-3 py-2 text-left text-xs"
            >
              <span class="font-semibold text-[var(--lmg-ink-muted)]">
                {copy.progress.directIpLabel}
              </span>
              <div class="font-telemetry flex flex-wrap gap-2 font-bold text-[var(--lmg-ink)]">
                {#each senderReady.local_ips as ip (ip)}
                  <code
                    class="rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-2 py-0.5"
                  >
                    {ip}:{senderReady.bind_port}
                  </code>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      </TechPanel>
    </div>
  {/if}

  <TechPanel title={phaseText} accent="blue">
    <div class="space-y-4">
      <div class="flex items-end justify-between gap-3">
        <span class="text-xs font-semibold text-[var(--lmg-ink-muted)]">
          {copy.progress.progressLabel}
        </span>
        <span class="font-display text-4xl tracking-wider text-[var(--lmg-ink)]">
          {#if percentage !== null}
            {percentage}%
          {:else}
            ···
          {/if}
        </span>
      </div>

      <!-- Data Blue Active Progress Bar -->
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
            class="h-full bg-[#0078D4] transition-all duration-200"
            style="width: {percentage}%"
          ></div>
        {:else}
          <div class="h-full w-1/3 animate-pulse bg-[#0078D4]"></div>
        {/if}
      </div>

      <!-- Readable Counters -->
      <div class="font-telemetry flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--lmg-ink-muted)]">
        <span>
          {#if event?.items_total && event.items_total > 0}
            {copy.progress.itemsCounter}: {event.items_done.toLocaleString()} / {event.items_total.toLocaleString()}
          {:else if event && event.items_done > 0}
            {copy.progress.itemsCounter}: {event.items_done.toLocaleString()}
          {:else}
            {copy.progress.itemsCounter}: —
          {/if}
        </span>

        <span>
          {#if event?.bytes_total && event.bytes_total > 0}
            {copy.progress.dataCounter}: {humanBytes(event.bytes_done)} / {humanBytes(event.bytes_total)}
          {:else if event && event.bytes_done > 0}
            {copy.progress.dataCounter}: {humanBytes(event.bytes_done)}
          {:else}
            {copy.progress.dataCounter}: —
          {/if}
        </span>
      </div>

      {#if event?.current_item}
        <div class="lmg-panel-muted rounded-xs px-3.5 py-2.5 text-xs">
          <span class="block font-semibold text-[var(--lmg-ink-muted)]">
            {copy.progress.currentItem}
          </span>
          <code class="font-telemetry mt-0.5 block break-all text-[var(--lmg-ink)]">
            {event.current_item}
          </code>
        </div>
      {/if}
    </div>
  </TechPanel>

  {#if confirmingCancel && !cancelling}
    <div
      role="alert"
      class="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[#E53935] border-l-3 bg-[var(--lmg-red-surface)] p-4 text-sm text-[var(--lmg-ink)]"
    >
      <p class="font-semibold">{copy.confirm.cancelPrompt}</p>
      <div class="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onclick={() => (confirmingCancel = false)}
          class="font-display min-h-10 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2 text-sm tracking-wider text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]"
        >
          {copy.confirm.keepRunning}
        </button>
        <button
          type="button"
          onclick={() => {
            confirmingCancel = false;
            onCancel();
          }}
          class="font-display min-h-10 cursor-pointer rounded-xs bg-[#E53935] px-4 py-2 text-sm tracking-wider text-white hover:bg-[#c62828]"
        >
          {copy.confirm.cancelYes}
        </button>
      </div>
    </div>
  {:else}
    <div class="flex justify-end">
      <button
        type="button"
        onclick={() => (confirmingCancel = true)}
        disabled={cancelling}
        class="font-display min-h-11 cursor-pointer rounded-xs border border-[#E53935] bg-[var(--lmg-surface)] px-5 py-2.5 text-base tracking-wider text-[var(--lmg-red)] transition-colors hover:bg-[var(--lmg-red-surface)] disabled:cursor-not-allowed disabled:opacity-50"
      >
        {cancelling ? copy.progress.cancelling : copy.progress.cancel}
      </button>
    </div>
  {/if}
</section>
