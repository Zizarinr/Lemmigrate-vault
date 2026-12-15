<script lang="ts">
  interface Props {
    code?: string;
    title: string;
    subtitle?: string;
    subtitleMono?: boolean;
    metric?: string | null;
    subMetric?: string | null;
    warning?: string | null;
    checked: boolean;
    disabled?: boolean;
    onToggle: (next: boolean) => void;
  }

  let {
    code = "",
    title,
    subtitle = "",
    subtitleMono = false,
    metric = null,
    subMetric = null,
    warning = null,
    checked,
    disabled = false,
    onToggle,
  }: Props = $props();
</script>

<div class="py-2.5 first:pt-0 last:pb-0">
  <label
    class="flex min-h-12 items-center justify-between gap-4 rounded-xs px-2 py-1.5 transition-colors {disabled
      ? 'cursor-not-allowed opacity-55'
      : 'cursor-pointer hover:bg-[var(--lmg-surface-muted)]'}"
  >
    <span class="flex items-start gap-3">
      <input
        type="checkbox"
        {checked}
        {disabled}
        onchange={(e) => onToggle((e.currentTarget as HTMLInputElement).checked)}
        class="mt-1 h-4 w-4 shrink-0 accent-[#4FA860]"
      />
      <span>
        <span class="flex flex-wrap items-center gap-2">
          {#if code}
            <span
              class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-1.5 py-0.5 text-[11px] font-bold tracking-wider text-[var(--lmg-ink-muted)]"
            >
              {code}
            </span>
          {/if}
          <span class="text-sm font-semibold text-[var(--lmg-ink)]">
            {title}
          </span>
        </span>
        {#if subtitle}
          <span
            class="mt-0.5 block break-all text-xs text-[var(--lmg-ink-muted)] {subtitleMono
              ? 'font-telemetry'
              : ''}"
          >
            {subtitle}
          </span>
        {/if}
      </span>
    </span>

    {#if metric || subMetric}
      <span class="shrink-0 text-right">
        {#if metric}
          <span class="font-telemetry block text-xs font-bold text-[var(--lmg-ink)]">
            {metric}
          </span>
        {/if}
        {#if subMetric}
          <span class="font-telemetry block text-xs text-[var(--lmg-ink-muted)]">
            {subMetric}
          </span>
        {/if}
      </span>
    {/if}
  </label>

  {#if warning}
    <p
      class="mt-1.5 ml-9 rounded-xs border-l-3 border-l-amber-500 bg-amber-100/70 px-3 py-2 text-xs text-[var(--lmg-ink)] dark:bg-amber-950/45"
    >
      {warning}
    </p>
  {/if}
</div>
