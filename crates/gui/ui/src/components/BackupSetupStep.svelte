<script lang="ts">
  import { onMount } from "svelte";
  import {
    estimateMachine,
    measureFolder,
    normalizeError,
    pickFolderPath,
    pickSaveArchivePath,
  } from "../lib/api";
  import { humanBytes } from "../lib/format";
  import type { Copy } from "../lib/i18n";
  import {
    createSelection,
    defaultSelectionForEstimate,
    hasAnySelectedModule,
    selectionEstimatedBytes,
    SYSTEM_MODULES,
  } from "../lib/modules";
  import type {
    CaptureRequest,
    ErrorInfo,
    FolderEstimate,
    Selection,
    SourceEstimate,
  } from "../lib/types";
  import ModuleRow from "./primitives/ModuleRow.svelte";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    onBack: () => void;
    onStartCapture: (request: CaptureRequest) => void;
  }

  let { copy, onBack, onStartCapture }: Props = $props();
  let headingEl: HTMLHeadingElement | undefined = $state();

  let loading = $state(true);
  let loadError: ErrorInfo | null = $state(null);
  let estimate: SourceEstimate | null = $state(null);

  let selection: Selection = $state(createSelection(true));
  let selectedPaths: Record<string, boolean> = $state({});
  let folders: FolderEstimate[] = $state([]);
  let archivePath = $state("");

  async function runDiscovery() {
    loading = true;
    loadError = null;
    try {
      const result = await estimateMachine();
      estimate = result;
      selection = defaultSelectionForEstimate(result);
      folders = result.folders;

      const nextSelected: Record<string, boolean> = {};
      for (const f of result.folders) {
        nextSelected[f.path] = f.exists;
      }
      selectedPaths = nextSelected;
    } catch (err) {
      loadError = normalizeError(err);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    headingEl?.focus();
    void runDiscovery();
  });

  async function handleAddCustomFolder() {
    const picked = await pickFolderPath();
    if (!picked) return;
    if (folders.some((f) => f.path.toLowerCase() === picked.toLowerCase())) {
      selectedPaths = { ...selectedPaths, [picked]: true };
      return;
    }
    try {
      const sized = await measureFolder(picked);
      folders = [...folders, sized];
      selectedPaths = { ...selectedPaths, [sized.path]: sized.exists };
    } catch (err) {
      loadError = normalizeError(err);
    }
  }

  async function handleBrowseSave() {
    const chosen = await pickSaveArchivePath("Lemmigrate-Backup.lmg");
    if (chosen) {
      archivePath = chosen;
    }
  }

  let totalSelectedBytes = $derived.by(() => {
    let sum = selectionEstimatedBytes(selection, estimate);
    for (const f of folders) {
      if (f.exists && selectedPaths[f.path]) {
        sum += f.bytes;
      }
    }
    return sum;
  });

  let activeDirectories = $derived(
    folders.filter((f) => f.exists && selectedPaths[f.path]).map((f) => f.path),
  );

  let canStart = $derived(
    !loading &&
      archivePath.trim().length > 0 &&
      (activeDirectories.length > 0 || hasAnySelectedModule(selection)),
  );

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!canStart) return;
    onStartCapture({
      archive_path: archivePath.trim(),
      directories: activeDirectories,
      selection: { ...selection },
    });
  }
</script>

<form onsubmit={submit} aria-labelledby="backup-heading" class="space-y-5">
  <div class="flex flex-wrap items-start justify-between gap-4">
    <div class="space-y-1">
      <div class="font-telemetry text-[11px] font-bold tracking-widest text-[#4FA860]">
        OP.01 // SOURCE CAPTURE CONFIGURATION
      </div>
      <h1
        id="backup-heading"
        bind:this={headingEl}
        tabindex="-1"
        class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none"
      >
        {copy.backup.heading}
      </h1>
      <p class="text-sm text-[var(--lmg-ink-muted)]">
        {copy.backup.lead}
      </p>
    </div>

    <button
      type="button"
      onclick={runDiscovery}
      disabled={loading}
      class="font-telemetry min-h-10 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-3.5 py-2 text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)] disabled:cursor-not-allowed disabled:opacity-50"
    >
      {loading ? copy.backup.scanningMachine : copy.backup.rescan}
    </button>
  </div>

  {#if loadError}
    <div
      role="alert"
      class="rounded-md border border-[#E53935] border-l-3 bg-[var(--lmg-red-surface)] p-4 text-sm text-[var(--lmg-ink)]"
    >
      <p class="font-semibold text-[var(--lmg-red)]">{loadError.message}</p>
      <p class="font-telemetry mt-1 text-xs text-[var(--lmg-ink-muted)]">{loadError.detail}</p>
    </div>
  {/if}

  <!-- SEC.01: Modular System Capabilities (driven by SYSTEM_MODULES registry) -->
  <TechPanel code="SEC.01" title={copy.backup.systemLegend} accent="green">
    {#snippet headerRight()}
      <StatusPill label={`${SYSTEM_MODULES.length} MOD`} tone="green" />
    {/snippet}

    <div class="divide-y divide-[var(--lmg-border)]">
      {#each SYSTEM_MODULES as mod (mod.id)}
        {@const available = mod.isAvailableOnSource(estimate)}
        <ModuleRow
          code={mod.code}
          title={mod.backupTitle(copy)}
          subtitle={mod.backupSubtitle(copy, estimate)}
          metric={mod.backupMetric(estimate)}
          warning={mod.backupWarning(copy, selection[mod.id])}
          checked={selection[mod.id]}
          disabled={!available}
          onToggle={(next) => {
            selection = { ...selection, [mod.id]: next };
          }}
        />
      {/each}
    </div>
  </TechPanel>

  <!-- SEC.02: User Profile Folders -->
  <TechPanel code="SEC.02" title={copy.backup.foldersLegend} accent="blue">
    {#snippet headerRight()}
      <StatusPill label={`${activeDirectories.length} / ${folders.length} DIR`} tone="blue" />
    {/snippet}

    <div class="divide-y divide-[var(--lmg-border)]">
      {#each folders as folder, idx (folder.path)}
        <ModuleRow
          code={`DIR.${String(idx + 1).padStart(2, "0")}`}
          title={folder.name}
          subtitle={folder.path}
          metric={folder.exists ? humanBytes(folder.bytes) : copy.backup.folderMissing}
          subMetric={folder.exists ? copy.backup.filesCount(folder.files) : null}
          checked={Boolean(selectedPaths[folder.path])}
          disabled={!folder.exists}
          onToggle={(next) => {
            selectedPaths = { ...selectedPaths, [folder.path]: next };
          }}
        />
      {/each}
    </div>

    <div class="mt-3 border-t border-[var(--lmg-border)] pt-3">
      <button
        type="button"
        onclick={handleAddCustomFolder}
        class="font-telemetry min-h-10 cursor-pointer rounded-xs border border-dashed border-[#0078D4] px-3.5 py-2 text-xs font-bold tracking-wider text-[var(--lmg-blue)] transition-colors hover:bg-[var(--lmg-blue-surface)]"
      >
        {copy.backup.addCustomFolder}
      </button>
    </div>
  </TechPanel>

  <!-- SEC.03: Output .lmg Archive Destination -->
  <TechPanel code="SEC.03" title={copy.backup.destinationLabel}>
    <label for="archive-out-input" class="sr-only">
      {copy.backup.destinationLabel}
    </label>
    <div class="flex flex-col gap-2 sm:flex-row">
      <input
        id="archive-out-input"
        type="text"
        required
        bind:value={archivePath}
        placeholder={copy.backup.destinationPlaceholder}
        class="font-telemetry min-h-11 flex-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-sm text-[var(--lmg-ink)]"
      />
      <button
        type="button"
        onclick={handleBrowseSave}
        class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border-strong)] bg-[var(--lmg-surface)] px-4 py-2 text-base tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
      >
        {copy.backup.browseSave}
      </button>
    </div>
  </TechPanel>

  <!-- Operational Execution Bar -->
  <div
    class="lmg-panel flex flex-wrap items-center justify-between gap-4 rounded-md border-l-3 border-l-[#4FA860] px-5 py-4 shadow-2xs"
  >
    <div aria-live="polite">
      <span class="font-telemetry block text-[11px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
        {copy.backup.estimatedTotal}
      </span>
      <strong class="font-display text-3xl tracking-wider text-[var(--lmg-ink)]">
        {humanBytes(totalSelectedBytes)}
      </strong>
    </div>

    <div class="flex items-center gap-3">
      <button
        type="button"
        onclick={onBack}
        class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2.5 text-base tracking-wider text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
      >
        {copy.backup.back}
      </button>
      <button
        type="submit"
        disabled={!canStart}
        class="font-display min-h-11 cursor-pointer rounded-xs bg-[#4FA860] px-6 py-2.5 text-base tracking-wider text-[#1A2D3C] shadow-2xs transition-colors hover:bg-[#8CD488] disabled:cursor-not-allowed disabled:opacity-45"
      >
        {copy.backup.startBackup} →
      </button>
    </div>
  </div>
</form>
