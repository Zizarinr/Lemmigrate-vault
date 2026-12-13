<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    code: string;
    title: string;
    accent?: "default" | "green" | "blue" | "red";
    headerRight?: Snippet;
    children: Snippet;
  }

  let {
    code,
    title,
    accent = "default",
    headerRight,
    children,
  }: Props = $props();

  const accentBorder: Record<NonNullable<Props["accent"]>, string> = {
    default: "border-l-2 border-l-[var(--lmg-border-strong)]",
    green: "border-l-3 border-l-[#4FA860]",
    blue: "border-l-3 border-l-[#0078D4]",
    red: "border-l-3 border-l-[#E53935]",
  };
</script>

<section class="lmg-panel rounded-md shadow-2xs {accentBorder[accent]}">
  <div
    class="lmg-hairline-b flex flex-wrap items-center justify-between gap-2 bg-[var(--lmg-surface-muted)] px-4 py-2.5"
  >
    <div class="flex items-center gap-2.5">
      <span
        class="font-telemetry rounded-xs bg-[var(--lmg-ink)] px-1.5 py-0.5 text-[11px] font-bold tracking-wider text-[var(--lmg-bg)]"
      >
        {code}
      </span>
      <h2 class="font-display text-lg tracking-wider text-[var(--lmg-ink)]">
        {title}
      </h2>
    </div>

    <div class="flex items-center gap-2.5">
      {#if headerRight}
        {@render headerRight()}
      {/if}
      <span
        aria-hidden="true"
        class="font-telemetry select-none text-xs font-bold text-[var(--lmg-ink-muted)]"
      >
        +
      </span>
    </div>
  </div>

  <div class="p-4 sm:p-5">
    {@render children()}
  </div>
</section>
