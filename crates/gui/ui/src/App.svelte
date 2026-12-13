<script lang="ts">
  import { onMount } from "svelte";
  import BackupSetupStep from "./components/BackupSetupStep.svelte";
  import ProgressStep from "./components/ProgressStep.svelte";
  import RestoreSetupStep from "./components/RestoreSetupStep.svelte";
  import StepHeader from "./components/StepHeader.svelte";
  import SummaryStep from "./components/SummaryStep.svelte";
  import WelcomeStep from "./components/WelcomeStep.svelte";
  import {
    cancelOperation,
    getEnvironmentInfo,
    isTauriRuntime,
    normalizeError,
    relaunchAsAdmin,
    startCapture,
    startRestore,
  } from "./lib/api";
  import { DICTIONARY, type Locale } from "./lib/i18n";
  import { applyTheme, loadSavedTheme, type ThemeMode } from "./lib/theme";
  import type {
    CaptureReport,
    CaptureRequest,
    EnvironmentInfo,
    ErrorInfo,
    ProgressEvent,
    RestoreOutcome,
    RestoreRequest,
    WizardMode,
    WizardStep,
  } from "./lib/types";

  let locale: Locale = $state("id");
  let copy = $derived(DICTIONARY[locale]);
  let themeMode: ThemeMode = $state(loadSavedTheme());

  let step: WizardStep = $state("welcome");
  let mode: WizardMode = $state("backup");
  let envInfo: EnvironmentInfo | null = $state(null);
  const isBrowserDemo = !isTauriRuntime();

  let latestProgress: ProgressEvent | null = $state(null);
  let cancelling = $state(false);
  let activeDryRun = $state(false);

  let captureReport: CaptureReport | null = $state(null);
  let restoreOutcome: RestoreOutcome | null = $state(null);
  let lastRestoreRequest: RestoreRequest | null = $state(null);
  let operationError: ErrorInfo | null = $state(null);

  $effect(() => {
    applyTheme(themeMode);
  });

  onMount(() => {
    if (typeof navigator !== "undefined" && !navigator.language.toLowerCase().startsWith("id")) {
      locale = "en";
    }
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
  }

  function setTheme(next: ThemeMode) {
    themeMode = next;
  }

  function handleSelectMode(chosen: WizardMode) {
    mode = chosen;
    operationError = null;
    captureReport = null;
    restoreOutcome = null;
    step = "setup";
  }

  async function handleStartCapture(request: CaptureRequest) {
    step = "progress";
    activeDryRun = false;
    cancelling = false;
    latestProgress = null;
    captureReport = null;
    restoreOutcome = null;
    operationError = null;

    try {
      captureReport = await startCapture(request, (ev) => {
        latestProgress = ev;
      });
    } catch (err) {
      operationError = normalizeError(err);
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
    captureReport = null;
    restoreOutcome = null;
    operationError = null;

    try {
      restoreOutcome = await startRestore(request, (ev) => {
        latestProgress = ev;
      });
    } catch (err) {
      operationError = normalizeError(err);
    } finally {
      step = "summary";
    }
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
    {copy}
    {envInfo}
    {isBrowserDemo}
    onToggleLocale={setLocale}
    onSetTheme={setTheme}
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
        initialArchivePath={lastRestoreRequest?.archive_path ?? ""}
        onBack={() => (step = "welcome")}
        onRelaunchAdmin={handleRelaunchAdmin}
        onStartRestore={handleStartRestore}
      />
    {:else if step === "progress"}
      <ProgressStep
        {copy}
        {mode}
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
        error={operationError}
        canApplyTestedRestore={lastRestoreRequest !== null}
        onApplyTestedRestore={handleApplyTestedRestore}
        onBackToSetup={() => (step = "setup")}
        onStartOver={() => (step = "welcome")}
      />
    {/if}
  </main>

  <footer
    class="border-t border-[var(--lmg-border)] bg-[var(--lmg-surface)]/85 px-6 py-2.5 backdrop-blur-xs"
  >
    <div
      class="font-telemetry mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-2 text-[11px] tracking-wider text-[var(--lmg-ink-muted)]"
    >
      <span>SYS.MIG // LEMMIGRATE v0.2 • TECHNICAL OPERATIONAL CONTROL</span>
      <span>SHA-256 VERIFIED PIPELINE • ZSTD (.LMG) • +</span>
    </div>
  </footer>
</div>
