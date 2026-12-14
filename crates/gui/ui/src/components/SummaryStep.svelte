<script lang="ts">
  import { onMount } from "svelte";
  import { formatStepStatus, humanBytes } from "../lib/format";
  import type { Copy } from "../lib/i18n";
  import { SYSTEM_MODULES } from "../lib/modules";
  import type {
    CaptureReport,
    ErrorInfo,
    LanSendOutcome,
    ReceiveReport,
    RestoreOutcome,
    StepStatus,
  } from "../lib/types";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    captureReport: CaptureReport | null;
    restoreOutcome: RestoreOutcome | null;
    lanSendOutcome?: LanSendOutcome | null;
    lanReceiveReport?: ReceiveReport | null;
    error: ErrorInfo | null;
    canApplyTestedRestore: boolean;
    onApplyTestedRestore: () => void;
    onProceedToRestore?: (archivePath: string) => void;
    onBackToSetup: () => void;
    onStartOver: () => void;
  }

  let {
    copy,
    captureReport,
    restoreOutcome,
    lanSendOutcome = null,
    lanReceiveReport = null,
    error,
    canApplyTestedRestore,
    onApplyTestedRestore,
    onProceedToRestore,
    onBackToSetup,
    onStartOver,
  }: Props = $props();

  let headingEl: HTMLHeadingElement | undefined = $state();

  onMount(() => {
    headingEl?.focus();
  });

  let isCancelled = $derived(error?.code === "cancelled");

  let hasChecksumIssues = $derived(
    restoreOutcome?.mode === "dry_run" && restoreOutcome.plan.issues.length > 0,
  );

  let heading = $derived.by(() => {
    if (isCancelled) return copy.summary.cancelledHeading;
    if (error || hasChecksumIssues) return copy.summary.errorHeading;
    if (lanSendOutcome) return copy.summary.lanSendSuccessHeading;
    if (lanReceiveReport) return copy.summary.lanReceiveSuccessHeading;
    if (captureReport) return copy.summary.backupSuccessHeading;
    if (restoreOutcome?.mode === "dry_run") return copy.summary.dryRunSuccessHeading;
    return copy.summary.restoreSuccessHeading;
  });

  let statusLabels = $derived({
    skippedPrefix: copy.summary.skippedPrefix,
    disabled: copy.summary.disabled,
  });

  function toneForStepStatus(st: StepStatus): "green" | "amber" | "neutral" {
    if (st.status === "done") return "green";
    if (st.status === "skipped") return "amber";
    return "neutral";
  }

  let dryRunCounts = $derived.by(() => {
    if (restoreOutcome?.mode !== "dry_run") return { toWrite: 0, toSkip: 0 };
    let toWrite = 0;
    let toSkip = 0;
    for (const f of restoreOutcome.plan.files) {
      if (f.action === "skip_existing") toSkip += 1;
      else toWrite += 1;
    }
    return { toWrite, toSkip };
  });
</script>

<section aria-labelledby="summary-heading" class="space-y-5">
  <div class="flex flex-wrap items-start justify-between gap-3">
    <div class="space-y-1">
      <div class="font-telemetry text-[11px] font-bold tracking-widest text-[var(--lmg-ink-muted)]">
        OPS.REPORT // EXECUTION AUDIT LOG
      </div>
      <h1
        id="summary-heading"
        bind:this={headingEl}
        tabindex="-1"
        class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none"
      >
        {heading}
      </h1>
      {#if isCancelled}
        <p class="text-sm text-[var(--lmg-ink-muted)]">
          {copy.summary.cancelledLead}
        </p>
      {/if}
    </div>

    {#if isCancelled}
      <StatusPill label="ABORTED" tone="amber" />
    {:else if error || hasChecksumIssues}
      <StatusPill label="FAULT" tone="red" />
    {:else if restoreOutcome?.mode === "dry_run"}
      <StatusPill label="VERIFIED // DRY-RUN" tone="blue" />
    {:else}
      <StatusPill label="COMPLETE // OK" tone="green" />
    {/if}
  </div>

  <!-- Error State (Operational Red #E53935) -->
  {#if error && !isCancelled}
    <div role="alert">
      <TechPanel code={`ERR.${error.code.toUpperCase()}`} title={error.message} accent="red">
        <details class="text-xs">
          <summary class="font-telemetry cursor-pointer font-bold uppercase tracking-wider text-[var(--lmg-red)]">
            {copy.summary.technicalDetail} ({error.code})
          </summary>
          <pre
            class="font-telemetry mt-2 overflow-x-auto whitespace-pre-wrap rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] p-3 text-[var(--lmg-ink)]"
          >{error.detail}</pre>
        </details>
      </TechPanel>
    </div>
  {/if}

  <!-- Backup Success Report -->
  {#if captureReport}
    {@const ratio =
      captureReport.pack.uncompressed_bytes > 0
        ? Math.round(
            (captureReport.pack.archive_bytes / captureReport.pack.uncompressed_bytes) * 100,
          )
        : 100}
    <TechPanel code="REP.CAPTURE" title={copy.summary.backupSuccessHeading} accent="green">
      {#snippet headerRight()}
        <StatusPill label={`ZSTD ${ratio}%`} tone="green" />
      {/snippet}

      <dl class="divide-y divide-[var(--lmg-border)] text-sm">
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 first:pt-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.archiveLocation}</dt>
          <dd class="font-telemetry break-all text-xs font-bold text-[var(--lmg-ink)]">
            {captureReport.archive_path}
          </dd>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.filesRow}</dt>
          <dd class="font-telemetry text-xs font-semibold text-[var(--lmg-ink)]">
            {captureReport.files.toLocaleString()} — {copy.summary.compressedStats(
              humanBytes(captureReport.pack.archive_bytes),
              humanBytes(captureReport.pack.uncompressed_bytes),
              ratio,
            )}
          </dd>
        </div>

        {#each SYSTEM_MODULES as mod (mod.id)}
          {@const st = mod.captureStatus(captureReport)}
          <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 last:pb-0">
            <dt class="flex items-center gap-2 font-medium text-[var(--lmg-ink-muted)]">
              <span
                class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--lmg-ink-muted)]"
              >
                {mod.code}
              </span>
              <span>{mod.summaryTitle(copy)}</span>
            </dt>
            <dd>
              <StatusPill
                label={formatStepStatus(st, statusLabels)}
                tone={toneForStepStatus(st)}
              />
            </dd>
          </div>
        {/each}
      </dl>
    </TechPanel>

    {#if captureReport.skipped.length > 0}
      <details
        class="lmg-panel rounded-md border-l-3 border-l-amber-500 p-4 text-xs text-[var(--lmg-ink)]"
      >
        <summary class="cursor-pointer font-semibold">
          {copy.summary.skippedFilesTitle(captureReport.skipped.length)}
        </summary>
        <ul class="font-telemetry mt-3 max-h-48 space-y-1.5 overflow-y-auto text-[var(--lmg-ink-muted)]">
          {#each captureReport.skipped as item (item.source)}
            <li>{item.source} — {item.reason}</li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}

  <!-- Restore Dry Run Report -->
  {#if restoreOutcome?.mode === "dry_run"}
    {@const plan = restoreOutcome.plan}
    {#if plan.issues.length > 0}
      <div role="alert">
        <TechPanel
          code="ERR.SHA256"
          title={copy.summary.checksumIssuesTitle(plan.issues.length)}
          accent="red"
        >
          <ul class="font-telemetry max-h-48 space-y-1 overflow-y-auto text-xs text-[var(--lmg-red)]">
            {#each plan.issues as issue (issue.relative_path)}
              <li>{issue.relative_path} ({issue.kind.type})</li>
            {/each}
          </ul>
        </TechPanel>
      </div>
    {:else}
      <TechPanel code="REP.DRYRUN" title={copy.summary.dryRunSuccessHeading} accent="blue">
        {#snippet headerRight()}
          <StatusPill label="SHA-256 PASS" tone="green" />
        {/snippet}

        <p class="mb-3 rounded-xs border border-[#4FA860]/40 bg-[var(--lmg-mint-surface)] px-3 py-2 text-xs font-semibold text-[var(--lmg-ink)]">
          ✓ {copy.summary.dryRunSummaryStats(dryRunCounts.toWrite, dryRunCounts.toSkip)}
        </p>

        <dl class="divide-y divide-[var(--lmg-border)] text-sm">
          {#each SYSTEM_MODULES as mod (mod.id)}
            <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 last:pb-0">
              <dt class="flex items-center gap-2 font-medium text-[var(--lmg-ink-muted)]">
                <span
                  class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--lmg-ink-muted)]"
                >
                  {mod.code}
                </span>
                <span>{mod.summaryTitle(copy)}</span>
              </dt>
              <dd class="font-telemetry text-xs font-bold text-[var(--lmg-ink)]">
                {mod.dryRunDetail(plan)}
              </dd>
            </div>
          {/each}
        </dl>
      </TechPanel>

      {#if plan.redirected_folders.length > 0}
        <details
          open
          class="lmg-panel rounded-md border-l-3 border-l-amber-500 p-4 text-xs text-[var(--lmg-ink)]"
        >
          <summary class="cursor-pointer font-semibold">
            {copy.summary.redirectedFoldersTitle(plan.redirected_folders.length)}
          </summary>
          <ul class="font-telemetry mt-2 space-y-1.5 text-[var(--lmg-ink-muted)]">
            {#each plan.redirected_folders as redir (redir.folder)}
              <li>
                <strong class="text-[var(--lmg-ink)]">{redir.folder}</strong>: {redir.original_target} →
                <strong class="text-[var(--lmg-ink)]">{redir.fallback_target}</strong> ({redir.reason})
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    {/if}
  {/if}

  <!-- Restore Applied Report -->
  {#if restoreOutcome?.mode === "applied"}
    {@const report = restoreOutcome.report}
    <TechPanel code="REP.RESTORE" title={copy.summary.restoreSuccessHeading} accent="green">
      <dl class="divide-y divide-[var(--lmg-border)] text-sm">
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 first:pt-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.filesRow}</dt>
          <dd class="font-telemetry text-xs font-bold text-[var(--lmg-ink)]">
            {report.files_written.toLocaleString()} ({humanBytes(report.bytes_written)}) · {report.files_skipped}
            {copy.summary.skippedPrefix}
          </dd>
        </div>

        {#each SYSTEM_MODULES as mod (mod.id)}
          {@const st = mod.restoreStatus(report)}
          <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 last:pb-0">
            <dt class="flex items-center gap-2 font-medium text-[var(--lmg-ink-muted)]">
              <span
                class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--lmg-ink-muted)]"
              >
                {mod.code}
              </span>
              <span>{mod.summaryTitle(copy)}</span>
            </dt>
            <dd>
              <StatusPill
                label={formatStepStatus(st, statusLabels)}
                tone={toneForStepStatus(st)}
              />
            </dd>
          </div>
        {/each}
      </dl>
    </TechPanel>

    {#if report.wifi_failures.length > 0}
      <details
        class="lmg-panel rounded-md border-l-3 border-l-[#E53935] p-4 text-xs text-[var(--lmg-ink)]"
      >
        <summary class="cursor-pointer font-semibold text-[var(--lmg-red)]">
          {copy.summary.wifiFailuresTitle(report.wifi_failures.length)}
        </summary>
        <ul class="font-telemetry mt-2 space-y-1 text-[var(--lmg-ink-muted)]">
          {#each report.wifi_failures as failure (failure)}
            <li>{failure}</li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if report.redirected_folders.length > 0}
      <details
        open
        class="lmg-panel rounded-md border-l-3 border-l-amber-500 p-4 text-xs text-[var(--lmg-ink)]"
      >
        <summary class="cursor-pointer font-semibold">
          {copy.summary.redirectedFoldersTitle(report.redirected_folders.length)}
        </summary>
        <ul class="font-telemetry mt-2 space-y-1.5 text-[var(--lmg-ink-muted)]">
          {#each report.redirected_folders as redir (redir.folder)}
            <li>
              <strong class="text-[var(--lmg-ink)]">{redir.folder}</strong>: {redir.original_target} →
              <strong class="text-[var(--lmg-ink)]">{redir.fallback_target}</strong> ({redir.reason})
            </li>
          {/each}
        </ul>
      </details>
    {/if}

    {#if report.file_failures.length > 0}
      <details
        class="lmg-panel rounded-md border-l-3 border-l-amber-500 p-4 text-xs text-[var(--lmg-ink)]"
      >
        <summary class="cursor-pointer font-semibold">
          {copy.summary.fileFailuresTitle(report.file_failures.length)}
        </summary>
        <ul class="font-telemetry mt-2 max-h-48 space-y-1 overflow-y-auto text-[var(--lmg-ink-muted)]">
          {#each report.file_failures as item (item.source)}
            <li>{item.source} — {item.reason}</li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}

  <!-- Direct LAN Send Report -->
  {#if lanSendOutcome}
    {@const tx = lanSendOutcome.send_report}
    <TechPanel code="REP.LAN.TX" title={copy.summary.lanSendSuccessHeading} accent="green">
      {#snippet headerRight()}
        <StatusPill label="SPAKE2 // VERIFIED" tone="green" />
      {/snippet}

      <dl class="divide-y divide-[var(--lmg-border)] text-sm">
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 first:pt-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.peerRow}</dt>
          <dd class="font-telemetry text-xs font-bold text-[var(--lmg-ink)]">{tx.peer_addr}</dd>
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.filesRow}</dt>
          <dd class="font-telemetry text-xs font-bold text-[var(--lmg-ink)]">
            {humanBytes(tx.archive_bytes)}
          </dd>
        </div>
        {#if tx.resumed_from_bytes > 0}
          <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
            <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.resumedRow}</dt>
            <dd class="font-telemetry text-xs font-bold text-[var(--lmg-blue)]">
              {humanBytes(tx.resumed_from_bytes)}
            </dd>
          </div>
        {/if}
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 last:pb-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.sha256Row}</dt>
          <dd class="font-telemetry break-all text-xs text-[var(--lmg-ink)]">
            {tx.archive_sha256}
          </dd>
        </div>
      </dl>
    </TechPanel>
  {/if}

  <!-- Direct LAN Receive Report -->
  {#if lanReceiveReport}
    <TechPanel code="REP.LAN.RX" title={copy.summary.lanReceiveSuccessHeading} accent="blue">
      {#snippet headerRight()}
        <StatusPill label="SHA-256 PASS" tone="green" />
      {/snippet}

      <dl class="divide-y divide-[var(--lmg-border)] text-sm">
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 first:pt-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.peerRow}</dt>
          <dd class="font-semibold text-[var(--lmg-ink)]">
            {lanReceiveReport.source_device} ({lanReceiveReport.source_os})
          </dd>
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.archiveLocation}</dt>
          <dd class="font-telemetry break-all text-xs font-bold text-[var(--lmg-ink)]">
            {lanReceiveReport.output_path}
          </dd>
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.filesRow}</dt>
          <dd class="font-telemetry text-xs font-bold text-[var(--lmg-ink)]">
            {humanBytes(lanReceiveReport.archive_bytes)}
          </dd>
        </div>
        {#if lanReceiveReport.resumed_from_bytes > 0}
          <div class="flex flex-wrap items-center justify-between gap-2 py-2.5">
            <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.resumedRow}</dt>
            <dd class="font-telemetry text-xs font-bold text-[var(--lmg-blue)]">
              {humanBytes(lanReceiveReport.resumed_from_bytes)}
            </dd>
          </div>
        {/if}
        <div class="flex flex-wrap items-center justify-between gap-2 py-2.5 last:pb-0">
          <dt class="font-medium text-[var(--lmg-ink-muted)]">{copy.summary.sha256Row}</dt>
          <dd class="font-telemetry break-all text-xs text-[var(--lmg-ink)]">
            {lanReceiveReport.archive_sha256}
          </dd>
        </div>
      </dl>
    </TechPanel>
  {/if}

  <div class="flex flex-wrap items-center justify-end gap-3 pt-1">
    <button
      type="button"
      onclick={onBackToSetup}
      class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2.5 text-base tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
    >
      {copy.summary.backToSetup}
    </button>

    {#if lanReceiveReport && onProceedToRestore}
      {@const receivedPath = lanReceiveReport.output_path}
      <button
        type="button"
        onclick={() => onProceedToRestore(receivedPath)}
        class="font-display min-h-11 cursor-pointer rounded-xs bg-[#4FA860] px-5 py-2.5 text-base tracking-wider text-[#1A2D3C] shadow-2xs transition-colors hover:bg-[#8CD488]"
      >
        {copy.summary.proceedToRestoreNow} →
      </button>
    {/if}

    {#if canApplyTestedRestore && restoreOutcome?.mode === "dry_run" && restoreOutcome.plan.issues.length === 0}
      <button
        type="button"
        onclick={onApplyTestedRestore}
        class="font-display min-h-11 cursor-pointer rounded-xs bg-[#4FA860] px-5 py-2.5 text-base tracking-wider text-[#1A2D3C] shadow-2xs transition-colors hover:bg-[#8CD488]"
      >
        {copy.summary.runRealRestoreNow} →
      </button>
    {/if}

    <button
      type="button"
      onclick={onStartOver}
      class="font-display min-h-11 cursor-pointer rounded-xs bg-[#0078D4] px-5 py-2.5 text-base tracking-wider text-white shadow-2xs transition-colors hover:bg-[#0064b5]"
    >
      {copy.summary.startOver}
    </button>
  </div>
</section>
