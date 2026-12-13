<script lang="ts">
  import { onMount } from "svelte";
  import {
    inspectArchive,
    normalizeError,
    pickFolderPath,
    pickOpenArchivePath,
  } from "../lib/api";
  import { formatIsoDate, humanBytes } from "../lib/format";
  import type { Copy, Locale } from "../lib/i18n";
  import {
    createSelection,
    defaultSelectionForArchive,
    selectionRequiresAdmin,
    SYSTEM_MODULES,
  } from "../lib/modules";
  import type {
    ArchiveSummary,
    EnvironmentInfo,
    ErrorInfo,
    RestoreRequest,
    Selection,
  } from "../lib/types";
  import ModuleRow from "./primitives/ModuleRow.svelte";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    locale: Locale;
    envInfo: EnvironmentInfo | null;
    initialArchivePath?: string;
    onBack: () => void;
    onRelaunchAdmin: () => void;
    onStartRestore: (request: RestoreRequest) => void;
  }

  let {
    copy,
    locale,
    envInfo,
    initialArchivePath = "",
    onBack,
    onRelaunchAdmin,
    onStartRestore,
  }: Props = $props();

  let headingEl: HTMLHeadingElement | undefined = $state();
  let archivePath = $state("");
  let destination = $state("");
  let inspecting = $state(false);
  let inspectError: ErrorInfo | null = $state(null);
  let summary: ArchiveSummary | null = $state(null);

  let selection: Selection = $state(createSelection(true));
  let overwrite = $state(false);
  let dryRun = $state(true);

  async function loadSummary(path: string) {
    if (!path.trim()) return;
    inspecting = true;
    inspectError = null;
    summary = null;
    try {
      const result = await inspectArchive(path.trim());
      summary = result;
      selection = defaultSelectionForArchive(result, envInfo);
    } catch (err) {
      inspectError = normalizeError(err);
    } finally {
      inspecting = false;
    }
  }

  onMount(() => {
    headingEl?.focus();
    destination = envInfo?.user_profile ?? "";
    if (initialArchivePath) {
      archivePath = initialArchivePath;
      void loadSummary(initialArchivePath);
    }
  });

  async function handlePickArchive() {
    const picked = await pickOpenArchivePath();
    if (picked) {
      archivePath = picked;
      await loadSummary(picked);
    }
  }

  async function handlePickDestination() {
    const picked = await pickFolderPath();
    if (picked) {
      destination = picked;
    }
  }

  let needsAdminAdvisory = $derived(
    Boolean(envInfo && !envInfo.is_elevated && !dryRun && selectionRequiresAdmin(selection)),
  );

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!archivePath.trim() || inspecting || inspectError !== null) return;
    onStartRestore({
      archive_path: archivePath.trim(),
      destination: destination.trim() || null,
      overwrite,
      dry_run: dryRun,
      selection: { ...selection },
    });
  }
</script>

<form onsubmit={submit} aria-labelledby="restore-heading" class="space-y-5">
  <div class="space-y-1">
    <div class="font-telemetry text-[11px] font-bold tracking-widest text-[var(--lmg-blue)]">
      OP.02 // TARGET RESTORE &amp; SHA-256 VERIFICATION
    </div>
    <h1
      id="restore-heading"
      bind:this={headingEl}
      tabindex="-1"
      class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none"
    >
      {copy.restore.heading}
    </h1>
    <p class="text-sm text-[var(--lmg-ink-muted)]">
      {copy.restore.lead}
    </p>
  </div>

  <!-- SEC.01: Source .lmg Archive Picker -->
  <TechPanel code="SEC.01" title={copy.restore.archiveLabel} accent="blue">
    <label for="archive-in-input" class="sr-only">
      {copy.restore.archiveLabel}
    </label>
    <div class="flex flex-col gap-2 sm:flex-row">
      <input
        id="archive-in-input"
        type="text"
        required
        bind:value={archivePath}
        onchange={() => loadSummary(archivePath)}
        placeholder={copy.restore.archivePlaceholder}
        class="font-telemetry min-h-11 flex-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-sm text-[var(--lmg-ink)]"
      />
      <button
        type="button"
        onclick={handlePickArchive}
        class="font-display min-h-11 cursor-pointer rounded-xs bg-[#0078D4] px-4 py-2 text-base tracking-wider text-white transition-colors hover:bg-[#0064b5]"
      >
        {copy.restore.browseOpen}
      </button>
    </div>

    {#if inspecting}
      <p aria-live="polite" class="font-telemetry mt-3 text-xs font-semibold text-[var(--lmg-blue)]">
        {copy.restore.inspecting}
      </p>
    {/if}

    {#if inspectError}
      <div
        role="alert"
        class="mt-3 rounded-xs border border-[#E53935] border-l-3 bg-[var(--lmg-red-surface)] p-3.5 text-sm text-[var(--lmg-ink)]"
      >
        <p class="font-semibold text-[var(--lmg-red)]">{inspectError.message}</p>
        <p class="font-telemetry mt-1 text-xs text-[var(--lmg-ink-muted)]">{inspectError.detail}</p>
      </div>
    {/if}
  </TechPanel>

  {#if summary}
    {@const activeSummary = summary}
    <!-- SEC.02: Detected Archive Telemetry -->
    <div aria-live="polite">
      <TechPanel code="SEC.02" title={copy.restore.sourceCardTitle} accent="green">
        {#snippet headerRight()}
          <StatusPill label={`SCHEMA v${activeSummary.manifest.schema_version}`} tone="green" />
        {/snippet}

        <dl class="grid gap-3 text-xs sm:grid-cols-3">
          <div class="lmg-panel-muted rounded-xs p-3">
            <dt class="font-telemetry text-[10px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
              {copy.restore.capturedFrom}
            </dt>
            <dd class="mt-1 font-semibold text-[var(--lmg-ink)]">
              {summary.manifest.source_os}
            </dd>
          </div>
          <div class="lmg-panel-muted rounded-xs p-3">
            <dt class="font-telemetry text-[10px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
              {copy.restore.capturedAt}
            </dt>
            <dd class="font-telemetry mt-1 font-semibold text-[var(--lmg-ink)]">
              {formatIsoDate(summary.manifest.created_at, locale)}
            </dd>
          </div>
          <div class="lmg-panel-muted rounded-xs p-3">
            <dt class="font-telemetry text-[10px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
              {copy.restore.archiveSize}
            </dt>
            <dd class="font-display mt-0.5 text-xl tracking-wider text-[var(--lmg-ink)]">
              {humanBytes(summary.archive_bytes)}
            </dd>
          </div>
        </dl>

        {#if summary.folders.length > 0}
          <div class="mt-3 flex flex-wrap gap-1.5">
            {#each summary.folders as folder (folder.name)}
              <span
                class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-2.5 py-1 text-xs font-semibold text-[var(--lmg-ink)]"
              >
                {folder.name}: {folder.file_count}
              </span>
            {/each}
          </div>
        {/if}
      </TechPanel>
    </div>

    <!-- SEC.03: Modular Restore Component Checklist (driven by SYSTEM_MODULES registry) -->
    <TechPanel code="SEC.03" title={copy.restore.categoriesLegend} accent="green">
      <div class="divide-y divide-[var(--lmg-border)]">
        <div class="flex min-h-11 flex-wrap items-center justify-between gap-2 px-2 pb-2.5">
          <div class="flex items-center gap-2">
            <span
              class="font-telemetry rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-1.5 py-0.5 text-[10px] font-bold tracking-wider text-[var(--lmg-ink-muted)]"
            >
              FILES.00
            </span>
            <span class="text-sm font-semibold text-[var(--lmg-ink)]">
              {copy.restore.foldersIncluded(summary.user_file_count)}
            </span>
          </div>
          <StatusPill label="SHA-256" tone="green" />
        </div>

        {#each SYSTEM_MODULES as mod (mod.id)}
          {@const present = mod.isPresentInArchive(summary)}
          {@const hostSupported = mod.isAvailableOnTarget(envInfo)}
          <ModuleRow
            code={mod.code}
            title={mod.restoreLabel(copy, summary)}
            subtitle={present && !hostSupported ? mod.targetUnavailableNote(copy) : ""}
            metric={!hostSupported && present
              ? "NO HW"
              : mod.requiresAdminOnRestore && present
                ? "ADMIN"
                : null}
            checked={selection[mod.id]}
            disabled={!present || !hostSupported}
            onToggle={(next) => {
              selection = { ...selection, [mod.id]: next };
            }}
          />
        {/each}
      </div>
    </TechPanel>
  {/if}

  <!-- SEC.04: Destination & Safety Controls -->
  <TechPanel code="SEC.04" title={copy.restore.optionsLegend}>
    <div class="space-y-4">
      <div>
        <label
          for="restore-dest-input"
          class="font-telemetry block text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]"
        >
          {copy.restore.destinationLabel}
        </label>
        <div class="mt-1.5 flex flex-col gap-2 sm:flex-row">
          <input
            id="restore-dest-input"
            type="text"
            bind:value={destination}
            class="font-telemetry min-h-10 flex-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3 py-2 text-sm text-[var(--lmg-ink)]"
          />
          <button
            type="button"
            onclick={handlePickDestination}
            class="font-display min-h-10 cursor-pointer rounded-xs border border-[var(--lmg-border-strong)] bg-[var(--lmg-surface)] px-3.5 py-2 text-sm tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
          >
            {copy.restore.browseDest}
          </button>
        </div>
      </div>

      <div class="divide-y divide-[var(--lmg-border)] border-t border-[var(--lmg-border)] pt-2">
        <ModuleRow
          code="SAFE.01"
          title={copy.restore.dryRunLabel}
          subtitle={copy.restore.dryRunDesc}
          metric="ZERO-RISK"
          checked={dryRun}
          onToggle={(next) => {
            dryRun = next;
          }}
        />
        <ModuleRow
          code="SAFE.02"
          title={copy.restore.overwriteLabel}
          subtitle={copy.restore.overwriteDesc}
          metric={overwrite ? "DESTRUCTIVE" : "PROTECTED"}
          checked={overwrite}
          onToggle={(next) => {
            overwrite = next;
          }}
        />
      </div>
    </div>
  </TechPanel>

  {#if needsAdminAdvisory}
    <div
      role="status"
      class="flex flex-wrap items-center justify-between gap-3 rounded-md border border-[#E53935]/60 border-l-3 border-l-[#E53935] bg-[var(--lmg-red-surface)] p-4 text-xs text-[var(--lmg-ink)]"
    >
      <div class="max-w-xl space-y-0.5">
        <p class="font-semibold text-[var(--lmg-red)]">{copy.restore.adminNoticeTitle}</p>
        <p class="text-[var(--lmg-ink-muted)]">{copy.restore.adminNoticeBody}</p>
      </div>
      <button
        type="button"
        onclick={onRelaunchAdmin}
        class="font-display min-h-10 cursor-pointer rounded-xs bg-[#E53935] px-4 py-2 text-sm tracking-wider text-white transition-colors hover:bg-[#c62828]"
      >
        {copy.relaunchAdmin}
      </button>
    </div>
  {/if}

  <div class="flex flex-wrap items-center justify-end gap-3">
    <button
      type="button"
      onclick={onBack}
      class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2.5 text-base tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
    >
      {copy.restore.back}
    </button>
    <button
      type="submit"
      disabled={!archivePath.trim() || inspecting || inspectError !== null}
      class="font-display min-h-11 cursor-pointer rounded-xs px-6 py-2.5 text-base tracking-wider shadow-2xs transition-colors disabled:cursor-not-allowed disabled:opacity-45 {dryRun
        ? 'bg-[#0078D4] text-white hover:bg-[#0064b5]'
        : 'bg-[#4FA860] text-[#1A2D3C] hover:bg-[#8CD488]'}"
    >
      {dryRun ? copy.restore.startDryRun : copy.restore.startRestore} →
    </button>
  </div>
</form>
