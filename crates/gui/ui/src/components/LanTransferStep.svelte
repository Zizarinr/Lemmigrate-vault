<script lang="ts">
  import { onMount } from "svelte";
  import {
    estimateMachine,
    measureFolder,
    normalizeError,
    pickFolderPath,
    pickOpenArchivePath,
    pickSaveArchivePath,
    scanLanPeers,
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
    DiscoveredPeer,
    ErrorInfo,
    FolderEstimate,
    LanReceiveRequest,
    LanRole,
    LanSendRequest,
    Selection,
    SourceEstimate,
  } from "../lib/types";
  import ModuleRow from "./primitives/ModuleRow.svelte";
  import StatusPill from "./primitives/StatusPill.svelte";
  import TechPanel from "./primitives/TechPanel.svelte";

  interface Props {
    copy: Copy;
    onBack: () => void;
    onStartLanSend: (request: LanSendRequest) => void;
    onStartLanReceive: (request: LanReceiveRequest) => void;
  }

  let { copy, onBack, onStartLanSend, onStartLanReceive }: Props = $props();
  let headingEl: HTMLHeadingElement | undefined = $state();

  type SendSourceMode = "live" | "existing";
  let role = $state<LanRole>("send");
  let sendSource = $state<SendSourceMode>("live");

  // Sender (Old PC) state
  let loadingEstimate = $state(true);
  let loadError: ErrorInfo | null = $state(null);
  let estimate: SourceEstimate | null = $state(null);
  let selection: Selection = $state(createSelection(true));
  let selectedPaths: Record<string, boolean> = $state({});
  let folders: FolderEstimate[] = $state([]);
  let existingArchivePath = $state("");
  let advertiseMdns = $state(true);

  // Receiver (New PC) state
  let scanningPeers = $state(false);
  let hasScannedOnce = $state(false);
  let peers: DiscoveredPeer[] = $state([]);
  let peerAddr = $state("");
  let pinInput = $state("");
  let saveArchivePath = $state("");

  async function runDiscovery() {
    loadingEstimate = true;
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
      loadingEstimate = false;
    }
  }

  async function handleScanPeers() {
    scanningPeers = true;
    loadError = null;
    try {
      const found = await scanLanPeers(2400);
      peers = found;
      hasScannedOnce = true;
      if (found.length === 1 && !peerAddr.trim() && found[0].addresses.length > 0) {
        peerAddr = `${found[0].addresses[0]}:${found[0].port}`;
      }
    } catch (err) {
      loadError = normalizeError(err);
    } finally {
      scanningPeers = false;
    }
  }

  onMount(() => {
    headingEl?.focus();
    void runDiscovery();
  });

  function switchRole(next: LanRole) {
    role = next;
    loadError = null;
    if (next === "receive" && !hasScannedOnce && !scanningPeers) {
      void handleScanPeers();
    }
  }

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

  async function handlePickExistingArchive() {
    const picked = await pickOpenArchivePath();
    if (picked) {
      existingArchivePath = picked;
    }
  }

  async function handlePickSavePath() {
    const chosen = await pickSaveArchivePath("Lemmigrate-Transfer.lmg");
    if (chosen) {
      saveArchivePath = chosen;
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

  let cleanedPin = $derived(pinInput.replace(/[\s-]/g, ""));
  let isValidPin = $derived(/^\d{6}$/.test(cleanedPin));

  let canStartSend = $derived(
    sendSource === "existing"
      ? existingArchivePath.trim().length > 0
      : !loadingEstimate && (activeDirectories.length > 0 || hasAnySelectedModule(selection)),
  );

  let canStartReceive = $derived(
    !scanningPeers && peerAddr.trim().length > 0 && isValidPin,
  );

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (role === "send") {
      if (!canStartSend) return;
      onStartLanSend({
        existing_archive_path:
          sendSource === "existing" ? existingArchivePath.trim() : null,
        directories: sendSource === "live" ? activeDirectories : [],
        selection: { ...selection },
        pin: null,
        advertise_mdns: advertiseMdns,
      });
    } else {
      if (!canStartReceive) return;
      onStartLanReceive({
        peer_addr: peerAddr.trim(),
        pin: cleanedPin,
        output_path: saveArchivePath.trim() || null,
      });
    }
  }
</script>

<form onsubmit={submit} aria-labelledby="lan-heading" class="space-y-5">
  <div class="space-y-1">
    <div class="font-telemetry text-[11px] font-bold tracking-widest text-[#4FA860]">
      OP.03 // DIRECT PEER-TO-PEER LAN TRANSFER (SPAKE2 + CHACHA20-POLY1305)
    </div>
    <h1
      id="lan-heading"
      bind:this={headingEl}
      tabindex="-1"
      class="font-display text-3xl tracking-wider text-[var(--lmg-ink)] outline-none"
    >
      {copy.lan.heading}
    </h1>
    <p class="text-sm text-[var(--lmg-ink-muted)]">
      {copy.lan.lead}
    </p>
  </div>

  <!-- SEC.00: Device Role Selector (Sender TX vs Receiver RX) -->
  <TechPanel code="SEC.00" title={copy.lan.roleLegend} accent={role === "send" ? "green" : "blue"}>
    <div role="radiogroup" aria-label={copy.lan.roleLegend} class="grid gap-3 sm:grid-cols-2">
      <button
        type="button"
        role="radio"
        aria-checked={role === "send"}
        onclick={() => switchRole("send")}
        class="cursor-pointer rounded-xs border p-4 text-left transition-colors {role === 'send'
          ? 'border-[#4FA860] border-l-3 bg-[var(--lmg-mint-surface)]'
          : 'border-[var(--lmg-border)] bg-[var(--lmg-surface)] hover:bg-[var(--lmg-surface-muted)]'}"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="font-telemetry text-[11px] font-bold tracking-wider text-[var(--lmg-ink-muted)]">
            ROLE.TX // SOURCE
          </span>
          {#if role === "send"}
            <StatusPill label="ACTIVE" tone="green" />
          {/if}
        </div>
        <span class="font-display mt-1 block text-xl tracking-wider text-[var(--lmg-ink)]">
          {copy.lan.sendRoleTitle}
        </span>
        <span class="mt-1 block text-xs leading-relaxed text-[var(--lmg-ink-muted)]">
          {copy.lan.sendRoleDesc}
        </span>
      </button>

      <button
        type="button"
        role="radio"
        aria-checked={role === "receive"}
        onclick={() => switchRole("receive")}
        class="cursor-pointer rounded-xs border p-4 text-left transition-colors {role === 'receive'
          ? 'border-[#0078D4] border-l-3 bg-[var(--lmg-blue-surface)]'
          : 'border-[var(--lmg-border)] bg-[var(--lmg-surface)] hover:bg-[var(--lmg-surface-muted)]'}"
      >
        <div class="flex items-center justify-between gap-2">
          <span class="font-telemetry text-[11px] font-bold tracking-wider text-[var(--lmg-ink-muted)]">
            ROLE.RX // TARGET
          </span>
          {#if role === "receive"}
            <StatusPill label="ACTIVE" tone="blue" />
          {/if}
        </div>
        <span class="font-display mt-1 block text-xl tracking-wider text-[var(--lmg-ink)]">
          {copy.lan.receiveRoleTitle}
        </span>
        <span class="mt-1 block text-xs leading-relaxed text-[var(--lmg-ink-muted)]">
          {copy.lan.receiveRoleDesc}
        </span>
      </button>
    </div>
  </TechPanel>

  {#if loadError}
    <div
      role="alert"
      class="rounded-md border border-[#E53935] border-l-3 bg-[var(--lmg-red-surface)] p-4 text-sm text-[var(--lmg-ink)]"
    >
      <p class="font-semibold text-[var(--lmg-red)]">{loadError.message}</p>
      <p class="font-telemetry mt-1 text-xs text-[var(--lmg-ink-muted)]">{loadError.detail}</p>
    </div>
  {/if}

  {#if role === "send"}
    <!-- SENDER FLOW (OLD PC) -->
    <TechPanel code="TX.01" title={copy.lan.sourceModeLegend} accent="green">
      <div class="flex flex-wrap gap-2">
        <button
          type="button"
          aria-pressed={sendSource === "live"}
          onclick={() => (sendSource = "live")}
          class="font-display min-h-10 cursor-pointer rounded-xs border px-4 py-1.5 text-sm tracking-wider transition-colors {sendSource ===
          'live'
            ? 'border-[#4FA860] bg-[#4FA860] text-[#1A2D3C]'
            : 'border-[var(--lmg-border)] bg-[var(--lmg-surface)] text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]'}"
        >
          {copy.lan.sourceLiveCapture}
        </button>
        <button
          type="button"
          aria-pressed={sendSource === "existing"}
          onclick={() => (sendSource = "existing")}
          class="font-display min-h-10 cursor-pointer rounded-xs border px-4 py-1.5 text-sm tracking-wider transition-colors {sendSource ===
          'existing'
            ? 'border-[#4FA860] bg-[#4FA860] text-[#1A2D3C]'
            : 'border-[var(--lmg-border)] bg-[var(--lmg-surface)] text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]'}"
        >
          {copy.lan.sourceExistingArchive}
        </button>
      </div>

      {#if sendSource === "existing"}
        <div class="mt-4">
          <label
            for="lan-existing-lmg"
            class="font-telemetry block text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]"
          >
            {copy.lan.existingArchiveLabel}
          </label>
          <div class="mt-1.5 flex flex-col gap-2 sm:flex-row">
            <input
              id="lan-existing-lmg"
              type="text"
              required
              bind:value={existingArchivePath}
              placeholder={copy.restore.archivePlaceholder}
              class="font-telemetry min-h-11 flex-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-sm text-[var(--lmg-ink)]"
            />
            <button
              type="button"
              onclick={handlePickExistingArchive}
              class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border-strong)] bg-[var(--lmg-surface)] px-4 py-2 text-base tracking-wider text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]"
            >
              {copy.restore.browseOpen}
            </button>
          </div>
        </div>
      {/if}

      <div class="mt-3 border-t border-[var(--lmg-border)] pt-2">
        <ModuleRow
          code="NET.MDNS"
          title={copy.lan.mdnsToggleLabel}
          subtitle={copy.lan.mdnsToggleDesc}
          metric={advertiseMdns ? "_LEMMIGRATE._TCP" : "DIRECT IP"}
          checked={advertiseMdns}
          onToggle={(next) => {
            advertiseMdns = next;
          }}
        />
      </div>
    </TechPanel>

    {#if sendSource === "live"}
      <TechPanel code="TX.02" title={copy.backup.systemLegend} accent="green">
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

      <TechPanel code="TX.03" title={copy.backup.foldersLegend} accent="blue">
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
    {/if}

    <div
      class="lmg-panel flex flex-wrap items-center justify-between gap-4 rounded-md border-l-3 border-l-[#4FA860] px-5 py-4 shadow-2xs"
    >
      <div aria-live="polite">
        {#if sendSource === "live"}
          <span class="font-telemetry block text-[11px] font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]">
            {copy.backup.estimatedTotal}
          </span>
          <strong class="font-display text-3xl tracking-wider text-[var(--lmg-ink)]">
            {humanBytes(totalSelectedBytes)}
          </strong>
        {:else}
          <span class="font-telemetry block text-xs font-bold text-[var(--lmg-ink-muted)]">
            SPAKE2 6-DIGIT PIN • CHACHA20-POLY1305 AEAD
          </span>
        {/if}
      </div>

      <div class="flex items-center gap-3">
        <button
          type="button"
          onclick={onBack}
          class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2.5 text-base tracking-wider text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]"
        >
          {copy.lan.back}
        </button>
        <button
          type="submit"
          disabled={!canStartSend}
          class="font-display min-h-11 cursor-pointer rounded-xs bg-[#4FA860] px-6 py-2.5 text-base tracking-wider text-[#1A2D3C] shadow-2xs transition-colors hover:bg-[#8CD488] disabled:cursor-not-allowed disabled:opacity-45"
        >
          {copy.lan.startSend} →
        </button>
      </div>
    </div>
  {:else}
    <!-- RECEIVER FLOW (NEW PC) -->
    <TechPanel code="RX.01" title={copy.lan.discoverLegend} accent="blue">
      {#snippet headerRight()}
        <button
          type="button"
          onclick={handleScanPeers}
          disabled={scanningPeers}
          class="font-telemetry min-h-8 cursor-pointer rounded-xs bg-[#0078D4] px-3 py-1 text-[11px] font-bold uppercase tracking-wider text-white transition-colors hover:bg-[#0064b5] disabled:cursor-not-allowed disabled:opacity-50"
        >
          {scanningPeers ? copy.lan.scanningNetwork : copy.lan.scanNetwork}
        </button>
      {/snippet}

      {#if peers.length > 0}
        <div class="space-y-2.5">
          {#each peers as peer (peer.session_id)}
            {@const endpoint =
              peer.addresses.length > 0 ? `${peer.addresses[0]}:${peer.port}` : ""}
            {@const isChosen = endpoint !== "" && peerAddr.trim() === endpoint}
            <div
              class="flex flex-wrap items-center justify-between gap-3 rounded-xs border p-3 {isChosen
                ? 'border-[#4FA860] bg-[var(--lmg-mint-surface)]'
                : 'border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)]'}"
            >
              <div>
                <div class="flex flex-wrap items-center gap-2">
                  <strong class="font-display text-lg tracking-wider text-[var(--lmg-ink)]">
                    {peer.device_name}
                  </strong>
                  <StatusPill label={humanBytes(peer.archive_bytes)} tone="blue" />
                </div>
                <div class="font-telemetry mt-0.5 text-xs text-[var(--lmg-ink-muted)]">
                  {peer.source_os} • {endpoint}
                </div>
              </div>

              <button
                type="button"
                onclick={() => {
                  if (endpoint) peerAddr = endpoint;
                }}
                class="font-display min-h-9 cursor-pointer rounded-xs px-3.5 py-1.5 text-sm tracking-wider transition-colors {isChosen
                  ? 'bg-[#4FA860] text-[#1A2D3C]'
                  : 'border border-[var(--lmg-border-strong)] bg-[var(--lmg-surface)] text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]'}"
              >
                {isChosen ? `✓ ${copy.lan.selectedPeer}` : copy.lan.selectPeer}
              </button>
            </div>
          {/each}
        </div>
      {:else}
        <p aria-live="polite" class="text-xs leading-relaxed text-[var(--lmg-ink-muted)]">
          {scanningPeers ? copy.lan.scanningNetwork : copy.lan.noPeersFound}
        </p>
      {/if}
    </TechPanel>

    <TechPanel code="RX.02" title={copy.lan.pinLabel} accent="green">
      <div class="grid gap-4 sm:grid-cols-2">
        <div>
          <label
            for="lan-peer-addr"
            class="font-telemetry block text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]"
          >
            {copy.lan.peerAddressLabel}
          </label>
          <input
            id="lan-peer-addr"
            type="text"
            required
            bind:value={peerAddr}
            placeholder={copy.lan.peerAddressPlaceholder}
            class="font-telemetry mt-1.5 min-h-11 w-full rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-sm text-[var(--lmg-ink)]"
          />
        </div>

        <div>
          <label
            for="lan-pin-input"
            class="font-telemetry block text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]"
          >
            {copy.lan.pinLabel}
          </label>
          <input
            id="lan-pin-input"
            type="text"
            inputmode="numeric"
            autocomplete="one-time-code"
            maxlength={7}
            required
            bind:value={pinInput}
            placeholder={copy.lan.pinPlaceholder}
            class="font-display mt-1.5 min-h-11 w-full rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-2xl tracking-[0.22em] text-[var(--lmg-ink)]"
          />
          <p class="mt-1 text-[11px] text-[var(--lmg-ink-muted)]">
            {copy.lan.pinHint}
          </p>
        </div>
      </div>

      <div class="mt-4 border-t border-[var(--lmg-border)] pt-3">
        <label
          for="lan-save-out"
          class="font-telemetry block text-xs font-bold uppercase tracking-wider text-[var(--lmg-ink-muted)]"
        >
          {copy.lan.saveArchiveLabel}
        </label>
        <div class="mt-1.5 flex flex-col gap-2 sm:flex-row">
          <input
            id="lan-save-out"
            type="text"
            bind:value={saveArchivePath}
            placeholder={copy.lan.saveArchivePlaceholder}
            class="font-telemetry min-h-10 flex-1 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface-muted)] px-3.5 py-2 text-xs text-[var(--lmg-ink)]"
          />
          <button
            type="button"
            onclick={handlePickSavePath}
            class="font-display min-h-10 cursor-pointer rounded-xs border border-[var(--lmg-border-strong)] bg-[var(--lmg-surface)] px-4 py-2 text-sm tracking-wider text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]"
          >
            {copy.backup.browseSave}
          </button>
        </div>
      </div>
    </TechPanel>

    <div class="flex flex-wrap items-center justify-end gap-3">
      <button
        type="button"
        onclick={onBack}
        class="font-display min-h-11 cursor-pointer rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-4 py-2.5 text-base tracking-wider text-[var(--lmg-ink)] hover:bg-[var(--lmg-surface-muted)]"
      >
        {copy.lan.back}
      </button>
      <button
        type="submit"
        disabled={!canStartReceive}
        class="font-display min-h-11 cursor-pointer rounded-xs bg-[#0078D4] px-6 py-2.5 text-base tracking-wider text-white shadow-2xs transition-colors hover:bg-[#0064b5] disabled:cursor-not-allowed disabled:opacity-45"
      >
        {copy.lan.startReceive} →
      </button>
    </div>
  {/if}
</form>
