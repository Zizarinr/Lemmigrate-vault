<script lang="ts">
  import { onMount } from "svelte";
  import BackupSetupStep from "./components/BackupSetupStep.svelte";
  import LanTransferStep from "./components/LanTransferStep.svelte";
  import ProgressStep from "./components/ProgressStep.svelte";
  import RestoreSetupStep from "./components/RestoreSetupStep.svelte";
  import StepHeader from "./components/StepHeader.svelte";
  import SummaryStep from "./components/SummaryStep.svelte";
  import TerminalDrawer from "./components/TerminalDrawer.svelte";
  import WelcomeStep from "./components/WelcomeStep.svelte";
  import {
    cancelOperation,
    getEnvironmentInfo,
    isTauriRuntime,
    normalizeError,
    relaunchAsAdmin,
    startCapture,
    startLanReceive,
    startLanSend,
    startRestore,
  } from "./lib/api";
  import { DICTIONARY, type Locale } from "./lib/i18n";
  import { applyFontScale, terminalStore } from "./lib/terminal.svelte";
  import { applyTheme, loadSavedTheme, type ThemeMode } from "./lib/theme";
  import type {
    CaptureReport,
    CaptureRequest,
    EnvironmentInfo,
    ErrorInfo,
    LanReceiveRequest,
    LanRole,
    LanSendOutcome,
    LanSendRequest,
    ProgressEvent,
    ReceiveReport,
    RestoreOutcome,
    RestoreRequest,
    SenderReady,
    WizardMode,
    WizardStep,
  } from "./lib/types";

  const LOCALE_STORAGE_KEY = "lemmigrate.locale";

  function loadInitialLocale(): Locale {
    if (typeof window !== "undefined") {
      try {
        const saved = window.localStorage.getItem(LOCALE_STORAGE_KEY);
        if (saved === "id" || saved === "en") return saved;
      } catch {
        // Fall through to browser language detection.
      }
    }
    if (typeof navigator !== "undefined" && !navigator.language.toLowerCase().startsWith("id")) {
      return "en";
    }
    return "id";
  }

  let locale = $state<Locale>(loadInitialLocale());
  let copy = $derived(DICTIONARY[locale]);
  let themeMode = $state<ThemeMode>(loadSavedTheme());

  let step = $state<WizardStep>("welcome");
  let mode = $state<WizardMode>("backup");
  let envInfo = $state<EnvironmentInfo | null>(null);
  const isBrowserDemo = !isTauriRuntime();

  let latestProgress = $state<ProgressEvent | null>(null);
  let lanRole = $state<LanRole>("send");
  let senderReady = $state<SenderReady | null>(null);
  let cancelling = $state(false);
  let activeDryRun = $state(false);

  let captureReport = $state<CaptureReport | null>(null);
  let restoreOutcome = $state<RestoreOutcome | null>(null);
  let lanSendOutcome = $state<LanSendOutcome | null>(null);
  let lanReceiveReport = $state<ReceiveReport | null>(null);
  let lastRestoreRequest = $state<RestoreRequest | null>(null);
  let preloadedRestorePath = $state("");
  let operationError = $state<ErrorInfo | null>(null);

  $effect(() => {
    applyTheme(themeMode);
  });

  onMount(() => {
    applyFontScale(terminalStore.fontScale);
    if (typeof document !== "undefined") {
      document.documentElement.lang = locale;
    }

    const mql = window.matchMedia("(prefers-color-scheme: dark)");
    const handleSchemeChange = () => {
      if (themeMode === "system") {
        applyTheme("system");
      }
    };
    mql.addEventListener("change", handleSchemeChange);

    void (async () => {
      try {
        envInfo = await getEnvironmentInfo();
      } catch {
        envInfo = null;
      }
    })();

    return () => {
      mql.removeEventListener("change", handleSchemeChange);
    };
  });

  function setLocale(next: Locale) {
    locale = next;
    if (typeof document !== "undefined") {
      document.documentElement.lang = next;
    }
    if (typeof window !== "undefined") {
      try {
        window.localStorage.setItem(LOCALE_STORAGE_KEY, next);
      } catch {
        // Ignore storage restrictions.
      }
    }
  }

  function setTheme(next: ThemeMode) {
    themeMode = next;
  }

  function resetOutcomes() {
    operationError = null;
    captureReport = null;
    restoreOutcome = null;
    lanSendOutcome = null;
    lanReceiveReport = null;
    senderReady = null;
  }

  function handleSelectMode(chosen: WizardMode) {
    mode = chosen;
    resetOutcomes();
    if (chosen !== "restore") {
      preloadedRestorePath = "";
    }
    step = "setup";
  }

  async function handleStartCapture(request: CaptureRequest) {
    step = "progress";
    activeDryRun = false;
    cancelling = false;
    latestProgress = null;
    resetOutcomes();

    try {
      captureReport = await startCapture(request, (ev) => {
        latestProgress = ev;
      });
    } catch (err) {
      operationError = normalizeError(err);
      terminalStore.log("err", `[error] ${operationError.message}`);
    } finally {
      step = "summary";
    }
  }

  async function handleStartRestore(request: RestoreRequest) {
    lastRestoreRequest = request;
    step = "progress";
    activeDryRun = request.dry_run;
    cancelling = false;
    latestProgress = null;
    resetOutcomes();

    try {
      restoreOutcome = await startRestore(request, (ev) => {
        latestProgress = ev;
      });
    } catch (err) {
      operationError = normalizeError(err);
      terminalStore.log("err", `[error] ${operationError.message}`);
    } finally {
      step = "summary";
    }
  }

  async function handleStartLanSend(request: LanSendRequest) {
    lanRole = "send";
    step = "progress";
    activeDryRun = false;
    cancelling = false;
    latestProgress = null;
    resetOutcomes();

    try {
      lanSendOutcome = await startLanSend(request, (ev) => {
        if (ev.kind === "ready") {
          senderReady = ev.data;
        } else {
          latestProgress = ev.data;
        }
      });
    } catch (err) {
      operationError = normalizeError(err);
      terminalStore.log("err", `[error] ${operationError.message}`);
    } finally {
      step = "summary";
    }
  }

  async function handleStartLanReceive(request: LanReceiveRequest) {
    lanRole = "receive";
    step = "progress";
    activeDryRun = false;
    cancelling = false;
    latestProgress = null;
    resetOutcomes();

    try {
      lanReceiveReport = await startLanReceive(request, (ev) => {
        latestProgress = ev;
      });
    } catch (err) {
      operationError = normalizeError(err);
      terminalStore.log("err", `[error] ${operationError.message}`);
    } finally {
      step = "summary";
    }
  }

  function handleProceedToRestore(archivePath: string) {
    preloadedRestorePath = archivePath;
    mode = "restore";
    resetOutcomes();
    step = "setup";
  }

  async function handleApplyTestedRestore() {
    if (!lastRestoreRequest) return;
    await handleStartRestore({
      ...lastRestoreRequest,
      dry_run: false,
    });
  }

  async function handleCancel() {
    cancelling = true;
    try {
      await cancelOperation();
    } catch {
      // Worker reports `Error::Cancelled` via its promise rejection.
    }
  }

  async function handleRelaunchAdmin() {
    try {
      await relaunchAsAdmin();
    } catch (err) {
      operationError = normalizeError(err);
    }
  }
</script>

<div class="flex min-h-screen flex-col text-[var(--lmg-ink)]">
  <a
    href="#wizard-main"
    class="sr-only focus:not-sr-only focus:fixed focus:top-3 focus:left-3 focus:z-50 focus:rounded-xs focus:bg-[#0078D4] focus:px-4 focus:py-2 focus:text-sm focus:font-semibold focus:text-white"
  >
    {copy.skipToMain}
  </a>

  <StepHeader
    {step}
    {locale}
    {themeMode}
    fontScale={terminalStore.fontScale}
    terminalVisible={terminalStore.visible}
    {copy}
    {envInfo}
    {isBrowserDemo}
    onToggleLocale={setLocale}
    onSetTheme={setTheme}
    onSetFontScale={(scale) => terminalStore.setFontScale(scale)}
    onSetTerminalVisible={(vis) => terminalStore.setVisible(vis)}
    onRelaunchAdmin={handleRelaunchAdmin}
  />

  <main id="wizard-main" class="mx-auto w-full max-w-4xl flex-1 px-4 py-6 sm:px-6 sm:py-8">
    {#if step === "welcome"}
      <WelcomeStep {copy} {envInfo} onSelectMode={handleSelectMode} />
    {:else if step === "setup" && mode === "backup"}
      <BackupSetupStep
        {copy}
        onBack={() => (step = "welcome")}
        onStartCapture={handleStartCapture}
      />
    {:else if step === "setup" && mode === "restore"}
      <RestoreSetupStep
        {copy}
        {locale}
        {envInfo}
        initialArchivePath={preloadedRestorePath || lastRestoreRequest?.archive_path || ""}
        onBack={() => (step = "welcome")}
        onRelaunchAdmin={handleRelaunchAdmin}
        onStartRestore={handleStartRestore}
      />
    {:else if step === "setup" && mode === "lan"}
      <LanTransferStep
        {copy}
        onBack={() => (step = "welcome")}
        onStartLanSend={handleStartLanSend}
        onStartLanReceive={handleStartLanReceive}
      />
    {:else if step === "progress"}
      <ProgressStep
        {copy}
        {mode}
        {lanRole}
        {senderReady}
        isDryRun={activeDryRun}
        event={latestProgress}
        {cancelling}
        onCancel={handleCancel}
      />
    {:else if step === "summary"}
      <SummaryStep
        {copy}
        {captureReport}
        {restoreOutcome}
        {lanSendOutcome}
        {lanReceiveReport}
        error={operationError}
        canApplyTestedRestore={lastRestoreRequest !== null}
        onApplyTestedRestore={handleApplyTestedRestore}
        onProceedToRestore={handleProceedToRestore}
        onBackToSetup={() => (step = "setup")}
        onStartOver={() => (step = "welcome")}
      />
    {/if}
  </main>

  {#if terminalStore.visible}
    <TerminalDrawer
      {copy}
      entries={terminalStore.entries}
      height={terminalStore.height}
      onResize={(nextHeight, persist) => terminalStore.setHeight(nextHeight, persist)}
      onClear={() => terminalStore.clear()}
      onHide={() => terminalStore.setVisible(false)}
    />
  {/if}

  <footer
    class="border-t border-[var(--lmg-border)] bg-[var(--lmg-surface)]/85 px-6 py-2.5 backdrop-blur-xs"
  >
    <div
      class="mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-2 text-xs text-[var(--lmg-ink-muted)]"
    >
      <span>Lemmigrate v0.3 — {copy.footerTagline}</span>
      <button
        type="button"
        aria-pressed={terminalStore.visible}
        onclick={() => terminalStore.toggleVisible()}
        class="font-telemetry inline-flex min-h-7 cursor-pointer items-center gap-1.5 rounded-xs border border-[var(--lmg-border)] bg-[var(--lmg-surface)] px-2.5 py-0.5 text-xs font-semibold text-[var(--lmg-ink)] transition-colors hover:bg-[var(--lmg-surface-muted)]"
      >
        <span aria-hidden="true">&gt;_</span>
        <span>
          {terminalStore.visible ? copy.a11y.terminalHide : copy.a11y.terminalShow}
          {copy.a11y.terminalLabel}
        </span>
      </button>
    </div>
  </footer>
</div>
