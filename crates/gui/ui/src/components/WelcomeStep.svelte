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

<section aria-labelledby="welcome-heading" class="space-y-6">
  <!-- Swiss Technical Hero Header -->
  <div class="lmg-panel rounded-md border-l-3 border-l-[#4FA860] p-5 shadow-2xs sm:p-6">
    <div
      class="font-telemetry mb-3 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--lmg-border)] pb-2.5 text-[11px] font-bold tracking-widest text-[var(--lmg-ink-muted)]"
    >
      <span>SYS.MIG // OPERATIONAL CONSOLE</span>
      <span>INTEGRITY: SHA-256 +</span>
    </div>

    <div class="flex flex-col items-start gap-4 sm:flex-row sm:items-center">
      <img
        src="/logo.png"
        alt=""
        aria-hidden="true"
        class="h-16 w-16 shrink-0 rounded-md border border-[var(--lmg-border)] object-cover shadow-xs"
      />
      <div class="space-y-1.5">
        <h1
          id="welcome-heading"
          bind:this={headingEl}
          tabindex="-1"
          class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none sm:text-4xl"
        >
          {copy.welcome.heading}
        </h1>
        <p class="max-w-2xl text-sm leading-relaxed text-[var(--lmg-ink-muted)]">
          {copy.welcome.lead}
        </p>
      </div>
    </div>
  </div>

  <!-- Modular Operation Mode Selector (driven by OPERATION_MODES registry) -->
  <div class="grid gap-4 md:grid-cols-3">
    {#each OPERATION_MODES as op (op.id)}
      {@const isGreen = op.accent === "green"}
      <button
        type="button"
        onclick={() => onSelectMode(op.id)}
        aria-describedby="mode-{op.id}-desc"
        class="lmg-panel group flex cursor-pointer flex-col justify-between rounded-md border-t-3 p-5 text-left shadow-2xs transition hover:-translate-y-0.5 hover:shadow-md {isGreen
          ? 'border-t-[#4FA860] hover:border-[#4FA860]'
          : 'border-t-[#0078D4] hover:border-[#0078D4]'}"
      >
        <div class="space-y-3">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <span
                class="font-telemetry rounded-xs bg-[var(--lmg-ink)] px-1.5 py-0.5 text-[11px] font-bold tracking-wider text-[var(--lmg-bg)]"
              >
                {op.code}
              </span>
              <span class="font-telemetry text-[11px] font-semibold text-[var(--lmg-ink-muted)]">
                {op.tag}
              </span>
            </div>
            <span
              aria-hidden="true"
              class="font-telemetry text-xs font-bold text-[var(--lmg-ink-muted)]"
            >
              +
            </span>
          </div>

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
          class="font-display mt-6 inline-flex min-h-11 w-full items-center justify-between rounded-xs px-4 py-2.5 text-base tracking-wider transition-colors {isGreen
            ? 'bg-[#4FA860] text-[#1A2D3C] group-hover:bg-[#8CD488]'
            : 'bg-[#0078D4] text-white group-hover:bg-[#0064b5]'}"
        >
          <span>{op.cta(copy)}</span>
          <span aria-hidden="true" class="font-telemetry text-sm font-bold">→</span>
        </span>
      </button>
    {/each}
  </div>

  <!-- Host Telemetry Readout Strip -->
  {#if envInfo}
    <div
      class="lmg-panel-muted flex flex-wrap items-center justify-between gap-3 rounded-md px-4 py-3 text-xs"
    >
      <div class="flex flex-wrap items-center gap-2">
        <StatusPill label={copy.welcome.detectedMachine} tone="green" />
        <strong class="font-semibold text-[var(--lmg-ink)]">{envInfo.source_os}</strong>
      </div>
      <div class="font-telemetry flex flex-wrap items-center gap-2 text-[11px] text-[var(--lmg-ink-muted)]">
        <code class="rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-2 py-0.5 text-[var(--lmg-ink)]">
          {envInfo.user_profile}
        </code>
        <span>• MODULES: {envInfo.modules.length}</span>
      </div>
    </div>
  {/if}
</section>
