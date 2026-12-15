<script lang="ts">
  import { onMount } from "svelte";
  import type { Copy } from "../lib/i18n";
  import { OPERATION_MODES } from "../lib/modules";
  import type { EnvironmentInfo, WizardMode } from "../lib/types";
  import StatusPill from "./primitives/StatusPill.svelte";

  interface Props {
    copy: Copy;
    envInfo: EnvironmentInfo | null;
    onSelectMode: (mode: WizardMode) => void;
  }

  let { copy, envInfo, onSelectMode }: Props = $props();
  let headingEl: HTMLHeadingElement | undefined = $state();

  onMount(() => {
    headingEl?.focus();
  });
</script>

<section aria-labelledby="welcome-heading" class="space-y-5">
  <!-- Concise Welcome Header -->
  <div class="space-y-1">
    <h1
      id="welcome-heading"
      bind:this={headingEl}
      tabindex="-1"
      class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none sm:text-4xl"
    >
      {copy.welcome.heading}
    </h1>
    <p class="text-sm text-[var(--lmg-ink-muted)]">
      {copy.welcome.lead}
    </p>
  </div>

  <!-- Equal-Weight 3-Card Mode Selection -->
  <div class="grid gap-4 md:grid-cols-3">
    {#each OPERATION_MODES as op (op.id)}
      <button
        type="button"
        onclick={() => onSelectMode(op.id)}
        aria-describedby="mode-{op.id}-desc"
        class="lmg-panel group flex h-full cursor-pointer flex-col justify-between rounded-md border-t-3 border-t-[#4FA860] p-5 text-left shadow-2xs transition hover:-translate-y-0.5 hover:border-[#4FA860] hover:shadow-md"
      >
        <div class="space-y-3">
          <span
            class="inline-block rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-2.5 py-1 text-xs font-semibold text-[var(--lmg-ink-muted)]"
          >
            {op.context(copy)}
          </span>

          <h2 class="font-display text-2xl tracking-wider text-[var(--lmg-ink)]">
            {op.title(copy)}
          </h2>

          <p
            id="mode-{op.id}-desc"
            class="text-sm leading-relaxed text-[var(--lmg-ink-muted)]"
          >
            {op.description(copy)}
          </p>
        </div>

        <span
          class="font-display mt-6 inline-flex min-h-11 w-full items-center justify-between rounded-xs bg-[#4FA860] px-4 py-2.5 text-base tracking-wider text-[#1A2D3C] transition-colors group-hover:bg-[#8CD488]"
        >
          <span>{op.cta(copy)}</span>
          <span aria-hidden="true" class="font-telemetry text-sm font-bold">→</span>
        </span>
      </button>
    {/each}
  </div>

  <!-- Device Readiness Strip -->
  {#if envInfo}
    <div
      class="lmg-panel-muted flex flex-wrap items-center justify-between gap-3 rounded-md px-4 py-3 text-xs"
    >
      <div class="flex flex-wrap items-center gap-2">
        <span class="font-semibold text-[var(--lmg-ink-muted)]">{copy.welcome.thisDevice}:</span>
        <strong class="font-semibold text-[var(--lmg-ink)]">{envInfo.source_os}</strong>
        <code
          class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-2 py-0.5 text-[var(--lmg-ink)]"
        >
          {envInfo.user_profile}
        </code>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <StatusPill
          label={envInfo.winget_available ? copy.welcome.appsReady : copy.welcome.appsMissing}
          tone={envInfo.winget_available ? "green" : "neutral"}
        />
        <StatusPill
          label={envInfo.wifi_available ? copy.welcome.wifiReady : copy.welcome.wifiMissing}
          tone={envInfo.wifi_available ? "green" : "neutral"}
        />
      </div>
    </div>
  {/if}
</section>
