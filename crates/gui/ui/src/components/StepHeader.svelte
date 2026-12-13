<script lang="ts">
  import type { Copy, Locale } from "../lib/i18n";
  import type { ThemeMode } from "../lib/theme";
  import type { EnvironmentInfo, WizardStep } from "../lib/types";
  import StatusPill from "./primitives/StatusPill.svelte";

  interface Props {
    step: WizardStep;
    locale: Locale;
    themeMode: ThemeMode;
    copy: Copy;
    envInfo: EnvironmentInfo | null;
    isBrowserDemo: boolean;
    onToggleLocale: (next: Locale) => void;
    onSetTheme: (next: ThemeMode) => void;
    onRelaunchAdmin: () => void;
  }

  let {
    step,
    locale,
    themeMode,
    copy,
    envInfo,
    isBrowserDemo,
    onToggleLocale,
    onSetTheme,
    onRelaunchAdmin,
  }: Props = $props();

  const orderedSteps: WizardStep[] = ["welcome", "setup", "progress", "summary"];
  let activeIndex = $derived(orderedSteps.indexOf(step));

  const themeChoices: { mode: ThemeMode; label: (c: Copy) => string }[] = [
    { mode: "light", label: (c) => c.themeLight },
    { mode: "dark", label: (c) => c.themeDark },
    { mode: "system", label: (c) => c.themeSystem },
  ];
</script>

<header class="border-b border-[var(--lmg-border)] bg-[var(--lmg-surface)]/95 backdrop-blur-xs">
  <div class="mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
    <!-- Brand Lockup with Official Mascot Icon & Bebas Neue Wordmark -->
    <div class="flex items-center gap-3">
      <img
        src="/logo.png"
        alt=""
        aria-hidden="true"
        class="h-10 w-10 shrink-0 rounded-md border border-[var(--lmg-border)] object-cover shadow-2xs"
      />
      <div class="leading-tight">
        <div class="flex items-baseline gap-2">
          <span class="font-display text-2xl tracking-wider text-[var(--lmg-ink)]">
            {copy.appTitle}
          </span>
          <span class="font-telemetry text-[10px] font-bold tracking-widest text-[#4FA860]">
            SYS.MIG // +
          </span>
        </div>
        <span class="block text-xs text-[var(--lmg-ink-muted)]">
          {copy.appSubtitle}
        </span>
      </div>
    </div>

    <!-- Operational Status, Theme Switcher & Language Switcher -->
    <div class="flex flex-wrap items-center gap-2">
      {#if isBrowserDemo}
        <StatusPill label={copy.demoModeBadge} tone="amber" />
      {/if}

      {#if envInfo}
        {#if envInfo.is_elevated}
          <StatusPill label={copy.adminBadge} tone="green" />
        {:else}
          <StatusPill label={copy.standardUserBadge} tone="neutral" />
          {#if !isBrowserDemo && step !== "progress"}
            <button
              type="button"
              onclick={onRelaunchAdmin}
              class="font-telemetry min-h-8 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-2.5 py-1 text-[11px] font-semibold uppercase tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
            >
              {copy.relaunchAdmin}
            </button>
          {/if}
        {/if}
      {/if}

      <!-- Light / Dark / Auto Theme Switcher -->
      <div
        role="group"
        aria-label={copy.themeGroupLabel}
        class="inline-flex rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
      >
        {#each themeChoices as choice (choice.mode)}
          {@const active = themeMode === choice.mode}
          <button
            type="button"
            aria-pressed={active}
            onclick={() => onSetTheme(choice.mode)}
            class="font-telemetry min-h-7 cursor-pointer rounded-xs px-2 text-[11px] font-bold uppercase tracking-wider transition-colors {active
              ? 'bg-[var(--lmg-ink)] text-[var(--lmg-bg)]'
              : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
          >
            {choice.label(copy)}
          </button>
        {/each}
      </div>

      <!-- Bilingual Switcher (ID / EN) -->
      <div
        role="group"
        aria-label="Language / Bahasa"
        class="inline-flex rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
      >
        <button
          type="button"
          aria-pressed={locale === "id"}
          onclick={() => onToggleLocale("id")}
          class="font-telemetry min-h-7 cursor-pointer rounded-xs px-2 text-[11px] font-bold tracking-wider transition-colors {locale ===
          'id'
            ? 'bg-[#4FA860] text-[#1A2D3C]'
            : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
        >
          ID
        </button>
        <button
          type="button"
          aria-pressed={locale === "en"}
          onclick={() => onToggleLocale("en")}
          class="font-telemetry min-h-7 cursor-pointer rounded-xs px-2 text-[11px] font-bold tracking-wider transition-colors {locale ===
          'en'
            ? 'bg-[#4FA860] text-[#1A2D3C]'
            : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
        >
          EN
        </button>
      </div>
    </div>
  </div>

  <!-- Swiss 4-Phase Operational Rail -->
  <nav aria-label="Migration Wizard Steps" class="mx-auto max-w-4xl px-4 pb-3 sm:px-6">
    <ol class="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
      {#each orderedSteps as item, idx}
        {@const isCurrent = idx === activeIndex}
        {@const isDone = idx < activeIndex}
        {@const stepCode = `0${idx + 1}`}
        <li
          aria-current={isCurrent ? "step" : undefined}
          class="flex items-center justify-between rounded-xs border px-2.5 py-1.5 transition-colors {isCurrent
            ? 'border-[#4FA860] bg-[#4FA860] text-[#1A2D3C]'
            : isDone
              ? 'border-[#4FA860]/60 bg-[var(--lmg-mint-surface)] text-[var(--lmg-green-strong)]'
              : 'border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] text-[var(--lmg-ink-muted)]'}"
        >
          <span class="font-display text-sm tracking-wider">
            {copy.steps[item]}
          </span>
          <span class="font-telemetry text-[10px] font-bold">
            {#if isDone}✓{:else}[{stepCode}]{/if}
          </span>
        </li>
      {/each}
    </ol>
  </nav>
</header>
