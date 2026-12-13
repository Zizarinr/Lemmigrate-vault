<script lang="ts">
  interface Props {
    label: string;
    tone?: "green" | "blue" | "red" | "amber" | "neutral";
  }

  let { label, tone = "neutral" }: Props = $props();

  const styles: Record<NonNullable<Props["tone"]>, string> = {
    green:
      "border-[#4FA860]/50 bg-[var(--lmg-mint-surface)] text-[var(--lmg-green-strong)]",
    blue:
      "border-[#0078D4]/50 bg-[var(--lmg-blue-surface)] text-[var(--lmg-blue)]",
    red:
      "border-[#E53935]/50 bg-[var(--lmg-red-surface)] text-[var(--lmg-red)]",
    amber:
      "border-amber-500/50 bg-amber-100/80 text-amber-900 dark:bg-amber-950/60 dark:text-amber-200",
    neutral:
      "border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] text-[var(--lmg-ink-muted)]",
  };

  const dotColors: Record<NonNullable<Props["tone"]>, string> = {
    green: "bg-[#4FA860]",
    blue: "bg-[#0078D4]",
    red: "bg-[#E53935]",
    amber: "bg-amber-500",
    neutral: "bg-[var(--lmg-ink-muted)]",
  };
</script>

<span
  class="font-telemetry inline-flex items-center gap-1.5 rounded-xs border px-2 py-0.5 text-[11px] font-semibold uppercase tracking-wider {styles[
    tone
  ]}"
>
  <span aria-hidden="true" class="h-1.5 w-1.5 rounded-full {dotColors[tone]}"></span>
  {label}
</span>
