<script lang="ts">
  import type { Copy, Locale } from "../lib/i18n";
  import type { ThemeMode } from "../lib/theme";
  import type { FontScale } from "../lib/types";

  interface Props {
    copy: Copy;
    locale: Locale;
    themeMode: ThemeMode;
    fontScale: FontScale;
    terminalVisible: boolean;
    onSetLocale: (next: Locale) => void;
    onSetTheme: (next: ThemeMode) => void;
    onSetFontScale: (next: FontScale) => void;
    onSetTerminalVisible: (next: boolean) => void;
  }

  let {
    copy,
    locale,
    themeMode,
    fontScale,
    terminalVisible,
    onSetLocale,
    onSetTheme,
    onSetFontScale,
    onSetTerminalVisible,
  }: Props = $props();

  let open = $state(false);
  let rootEl: HTMLDivElement | undefined = $state();

  function handleWindowClick(event: MouseEvent) {
    if (!open || !rootEl) return;
    if (!rootEl.contains(event.target as Node)) {
      open = false;
    }
  }

  function handleWindowKeydown(event: KeyboardEvent) {
    if (open && event.key === "Escape") {
      open = false;
    }
  }

  const themeOptions: { mode: ThemeMode; label: (c: Copy) => string }[] = [
    { mode: "light", label: (c) => c.a11y.themeLight },
    { mode: "dark", label: (c) => c.a11y.themeDark },
    { mode: "system", label: (c) => c.a11y.themeSystem },
  ];
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<div bind:this={rootEl} class="relative">
  <button
    type="button"
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={() => (open = !open)}
    class="inline-flex min-h-9 cursor-pointer items-center gap-1.5 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-3 py-1.5 text-xs font-semibold text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
  >
    <span aria-hidden="true" class="text-sm leading-none">⚙</span>
    <span>{copy.a11y.menuButton}</span>
    {#if terminalVisible}
      <span
        aria-hidden="true"
        class="font-telemetry rounded-xs bg-[#4FA860] px-1 py-0.2 text-[10px] font-bold text-[#1A2D3C]"
      >
        &gt;_
      </span>
    {/if}
  </button>

  {#if open}
    <div
      role="dialog"
      aria-label={copy.a11y.panelTitle}
      class="lmg-panel absolute right-0 z-40 mt-2 w-72 rounded-md border-t-3 border-t-[#4FA860] p-4 shadow-lg"
    >
      <div class="mb-3 flex items-center justify-between border-b border-[var(--lmg-border)] pb-2">
        <span class="font-display text-base tracking-wider text-[var(--lmg-ink)]">
          {copy.a11y.panelTitle}
        </span>
        <button
          type="button"
          aria-label="Close"
          onclick={() => (open = false)}
          class="min-h-7 min-w-7 cursor-pointer rounded-xs text-sm font-bold text-[var(--lmg-ink-muted)] hover:bg-[var(--lmg-surface-muted)] hover:text-[var(--lmg-ink)]"
        >
          ✕
        </button>
      </div>

      <div class="space-y-3.5 text-xs">
        <!-- Language (ID / EN) -->
        <div>
          <span class="mb-1.5 block font-semibold text-[var(--lmg-ink-muted)]">
            {copy.a11y.languageLabel}
          </span>
          <div
            role="group"
            aria-label={copy.a11y.languageLabel}
            class="grid grid-cols-2 gap-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
          >
            <button
              type="button"
              aria-pressed={locale === "id"}
              onclick={() => onSetLocale("id")}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {locale ===
              'id'
                ? 'bg-[#4FA860] text-[#1A2D3C]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              Indonesia
            </button>
            <button
              type="button"
              aria-pressed={locale === "en"}
              onclick={() => onSetLocale("en")}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {locale ===
              'en'
                ? 'bg-[#4FA860] text-[#1A2D3C]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              English
            </button>
          </div>
        </div>

        <!-- Color Theme -->
        <div>
          <span class="mb-1.5 block font-semibold text-[var(--lmg-ink-muted)]">
            {copy.a11y.themeLabel}
          </span>
          <div
            role="group"
            aria-label={copy.a11y.themeLabel}
            class="grid grid-cols-3 gap-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
          >
            {#each themeOptions as opt (opt.mode)}
              {@const active = themeMode === opt.mode}
              <button
                type="button"
                aria-pressed={active}
                onclick={() => onSetTheme(opt.mode)}
                class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {active
                  ? 'bg-[var(--lmg-ink)] text-[var(--lmg-bg)]'
                  : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
              >
                {opt.label(copy)}
              </button>
            {/each}
          </div>
        </div>

        <!-- Text Size Scaling -->
        <div>
          <span class="mb-1.5 block font-semibold text-[var(--lmg-ink-muted)]">
            {copy.a11y.textSizeLabel}
          </span>
          <div
            role="group"
            aria-label={copy.a11y.textSizeLabel}
            class="grid grid-cols-2 gap-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
          >
            <button
              type="button"
              aria-pressed={fontScale === "normal"}
              onclick={() => onSetFontScale("normal")}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {fontScale ===
              'normal'
                ? 'bg-[var(--lmg-ink)] text-[var(--lmg-bg)]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              {copy.a11y.textNormal}
            </button>
            <button
              type="button"
              aria-pressed={fontScale === "large"}
              onclick={() => onSetFontScale("large")}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {fontScale ===
              'large'
                ? 'bg-[var(--lmg-ink)] text-[var(--lmg-bg)]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              {copy.a11y.textLarge}
            </button>
          </div>
        </div>

        <!-- Live Terminal Toggle -->
        <div>
          <span class="mb-1.5 block font-semibold text-[var(--lmg-ink-muted)]">
            {copy.a11y.terminalLabel} (&gt;_)
          </span>
          <div
            role="group"
            aria-label={copy.a11y.terminalLabel}
            class="grid grid-cols-2 gap-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-0.5"
          >
            <button
              type="button"
              aria-pressed={!terminalVisible}
              onclick={() => onSetTerminalVisible(false)}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {!terminalVisible
                ? 'bg-[var(--lmg-ink)] text-[var(--lmg-bg)]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              {copy.a11y.terminalHide}
            </button>
            <button
              type="button"
              aria-pressed={terminalVisible}
              onclick={() => onSetTerminalVisible(true)}
              class="min-h-8 cursor-pointer rounded-xs px-2 font-semibold transition-colors {terminalVisible
                ? 'bg-[#4FA860] text-[#1A2D3C]'
                : 'text-[var(--lmg-ink-muted)] hover:text-[var(--lmg-ink)]'}"
            >
              {copy.a11y.terminalShow}
            </button>
          </div>
        </div>
      </div>
    </div>
  {/if}
</div>
