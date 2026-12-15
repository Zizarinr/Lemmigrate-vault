<script lang="ts">
  import type { Copy, Locale } from "../lib/i18n";
  import type { ThemeMode } from "../lib/theme";
  import type { EnvironmentInfo, FontScale, WizardStep } from "../lib/types";
  import AccessibilityMenu from "./AccessibilityMenu.svelte";
  import StatusPill from "./primitives/StatusPill.svelte";

  interface Props {
    step: WizardStep;
    locale: Locale;
    themeMode: ThemeMode;
    fontScale: FontScale;
    terminalVisible: boolean;
    copy: Copy;
    envInfo: EnvironmentInfo | null;
    isBrowserDemo: boolean;
    onToggleLocale: (next: Locale) => void;
    onSetTheme: (next: ThemeMode) => void;
    onSetFontScale: (next: FontScale) => void;
    onSetTerminalVisible: (next: boolean) => void;
    onRelaunchAdmin: () => void;
  }

  let {
    step,
    locale,
    themeMode,
    fontScale,
    terminalVisible,
    copy,
    envInfo,
    isBrowserDemo,
    onToggleLocale,
    onSetTheme,
    onSetFontScale,
    onSetTerminalVisible,
    onRelaunchAdmin,
  }: Props = $props();

  const orderedSteps: WizardStep[] = ["welcome", "setup", "progress", "summary"];
  let activeIndex = $derived(orderedSteps.indexOf(step));
</script>

<header class="border-b border-[var(--lmg-border)] bg-[var(--lmg-surface)]/95 backdrop-blur-xs">
  <div class="mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-3 px-4 py-3 sm:px-6">
    <!-- Brand Lockup -->
    <div class="flex items-center gap-3">
      <img
        src="/logo.png"
        alt=""
        aria-hidden="true"
        class="h-10 w-10 shrink-0 rounded-md border border-[var(--lmg-border)] object-cover shadow-2xs"
      />
      <div class="leading-tight">
        <span class="font-display block text-2xl tracking-wider text-[var(--lmg-ink)]">
          {copy.appTitle}
        </span>
        <span class="block text-xs text-[var(--lmg-ink-muted)]">
          {copy.appSubtitle}
        </span>
      </div>
    </div>

    <!-- Privilege Status & Consolidated Display / Accessibility Menu -->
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
              class="min-h-9 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-3 py-1.5 text-xs font-semibold text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
            >
              {copy.relaunchAdmin}
            </button>
          {/if}
        {/if}
      {/if}

      <AccessibilityMenu
        {copy}
        {locale}
        {themeMode}
        {fontScale}
        {terminalVisible}
        onSetLocale={onToggleLocale}
        onSetTheme={onSetTheme}
        onSetFontScale={onSetFontScale}
        onSetTerminalVisible={onSetTerminalVisible}
      />
    </div>
  </div>

  <!-- 4-Step Progress Rail -->
  <nav aria-label="Migration Wizard Steps" class="mx-auto max-w-4xl px-4 pb-3 sm:px-6">
    <ol class="grid grid-cols-2 gap-1.5 sm:grid-cols-4">
      {#each orderedSteps as item, idx}
        {@const isCurrent = idx === activeIndex}
        {@const isDone = idx < activeIndex}
        <li
          aria-current={isCurrent ? "step" : undefined}
          class="flex items-center justify-between rounded-xs border px-3 py-1.5 transition-colors {isCurrent
            ? 'border-[#4FA860] bg-[#4FA860] text-[#1A2D3C]'
            : isDone
              ? 'border-[#4FA860]/60 bg-[var(--lmg-mint-surface)] text-[var(--lmg-green-strong)]'
              : 'border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] text-[var(--lmg-ink-muted)]'}"
        >
          <span class="font-display text-sm tracking-wider">
            {copy.steps[item]}
          </span>
          {#if isDone}
            <span aria-hidden="true" class="text-xs font-bold">✓</span>
          {/if}
        </li>
      {/each}
    </ol>
  </nav>
</header>
