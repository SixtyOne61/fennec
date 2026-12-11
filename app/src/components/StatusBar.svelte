<script lang="ts">
  import { enableRemoteInProject } from "../lib/actions.svelte";
  import { stopAiServers } from "../lib/aiActions";
  import { t } from "../lib/i18n.svelte";
  import { app, problems, showError, showProblemsOf } from "../lib/state.svelte";
  import { runtimeLabel, semanticLabel, statusLabel } from "../lib/aiInstall";
  import { api } from "../lib/ipc";
  import Icon from "./Icon.svelte";
  import ToastHistory from "./ToastHistory.svelte";
  import { checkForUpdates, update, updateLabel } from "../lib/update.svelte";

  let historyOpen = $state(false);

  /** Download of the `ai` module in progress (shared by every window). */
  const aiLabel = $derived(statusLabel(app.aiInstall, t));
  /** The AI model loading or in memory, or why it failed: the explanation model when it is up, else the embedding one. */
  const aiRuntime = $derived(runtimeLabel(app.llmRuntime && app.llmRuntime.state !== "stopped" ? app.llmRuntime : app.aiRuntime, t));
  /** Semantic search: "Prepare" while never done, progress while it works. */
  const semantic = $derived(semanticLabel(app.semantic, t));

  const isUnreal = $derived(app.project?.info.provider === "unreal");

  /** Module `debug`: the session (running, paused at `file:line`), loaded while one exists. */
  const inSession = $derived(app.debugPhase !== "none");
  const DebugStatusItem = $derived(inSession ? import("../modules/debug/DebugStatusItem.svelte") : null);

  const counts = $derived.by(() => {
    const c = { crash: 0, error: 0, warning: 0 };
    for (const p of problems.values()) {
      const s = p.diagnostic.severity;
      if (s !== "info") c[s]++;
    }
    return c;
  });

  /** The editor Fennec started is still loading: its session is not seen yet. */
  const editorLoading = $derived(isUnreal && app.runMode === "editor" && app.run.running && !app.editor.running);

  /** The symbol index, while it works (and its size once it is done). */
  const indexLabel = $derived.by(() => {
    const s = app.index;
    if (!s) return null;
    if (s.state === "paused") return t("status.indexPaused");
    if (s.state === "indexing") {
      return s.total > 0 ? t("status.indexing", { done: s.done, total: s.total }) : t("status.indexScanning");
    }
    return t("status.indexReady", { symbols: s.symbols.toLocaleString(), files: s.files.toLocaleString() });
  });

  /** The engine headers, while they are on. */
  const engineLabel = $derived.by(() => {
    const e = app.index?.engine;
    if (!e) return null;
    if (e.state === "paused") return t("status.engineIndexPaused");
    if (e.state === "indexing") {
      return e.total > 0 ? t("status.engineIndexing", { done: e.done, total: e.total }) : t("status.engineScanning");
    }
    return t("status.engineReady", { symbols: e.symbols.toLocaleString() });
  });

  const stateLabel = $derived(
    app.build.running
      ? t("status.building")
      : editorLoading
        ? t("status.editorLaunching")
        : app.run.running
          ? t("status.running")
          : t("status.idle"),
  );
</script>

<footer class="status" class:busy={app.build.running || editorLoading}>
  {#if DebugStatusItem && !app.build.running}
    <!-- A debug session says its own state: running, paused at file:line. -->
    {#await DebugStatusItem then m}<m.default />{/await}
  {:else}
    <span class="item">
      {#if app.build.running || editorLoading}<span class="spinner" aria-hidden="true"></span>{/if}
      {stateLabel}
    </span>
  {/if}

  {#if isUnreal}
    <span class="item" title={app.editor.external ? t("status.editorExternal") : ""}>
      <span class="dot" class:on={app.editor.running}></span>
      {app.editor.running ? (app.editor.external ? t("status.editorExternal") : t("status.editorRunning")) : t("status.noEditor")}
    </span>
    {#if app.editor.running}
      {#if app.editor.connected}
        <span class="item ok" title={t("status.editorConnected")}><Icon name="plug" size={13} />{t("status.editorConnected")}</span>
      {:else if app.editor.discoveryError}
        <span class="item faint" title={t("status.discoveryUnavailableHint", { error: app.editor.discoveryError })}>
          <Icon name="plug" size={13} />{t("status.discoveryUnavailable")}
        </span>
      {:else if app.editor.external && !app.remoteEnabledInProject}
        <button class="item link" onclick={enableRemoteInProject} title={t("status.editorNotConnected")}>
          <Icon name="plug" size={13} />{t("status.enableRemote")}
        </button>
      {/if}
    {/if}
  {/if}

  {#if indexLabel && app.index}
    <span class="item faint" title={t("status.indexHint")}>
      {#if app.index.state === "indexing"}<span class="spinner" aria-hidden="true"></span>{/if}
      {indexLabel}
    </span>
    {#if engineLabel && app.index.engine}
      <span class="item faint" title={t("status.engineHint")}>
        {#if app.index.engine.state === "indexing"}<span class="spinner" aria-hidden="true"></span>{/if}
        {engineLabel}
      </span>
    {/if}
  {/if}

  {#if semantic}
    {#if semantic.prepare}
      <button
        class="item link"
        class:sev-error={!!semantic.error}
        onclick={() => api.semanticPrepare().catch(showError)}
        title={semantic.error ?? t("semantic.prepareHint")}
      >
        {semantic.text}
      </button>
    {:else}
      <span class="item faint" title={t("semantic.hint")}>
        {#if semantic.busy}<span class="spinner" aria-hidden="true"></span>{/if}
        {semantic.text}
        {#if semantic.cancel}
          <button class="item cancel" onclick={() => api.semanticCancel().catch(showError)} title={t("semantic.cancel")} aria-label={t("semantic.cancel")}>
            <Icon name="x" size={11} />
          </button>
        {/if}
      </span>
    {/if}
  {/if}
  {#if aiRuntime}
    <span
      class="item"
      class:faint={!aiRuntime.error}
      class:sev-error={!!aiRuntime.error}
      title={aiRuntime.error ?? (aiRuntime.loading ? t("ai.runtime.hint") : t("ai.runtime.readyHint"))}
    >
      {#if aiRuntime.loading}<span class="spinner" aria-hidden="true"></span>{:else if !aiRuntime.error}<span class="dot on" aria-hidden="true"></span>{/if}
      {aiRuntime.text}
      {#if aiRuntime.stoppable}
        <button class="item cancel" onclick={stopAiServers} title={t("ai.runtime.stop")} aria-label={t("ai.runtime.stop")}>
          <Icon name="x" size={11} />
        </button>
      {/if}
    </span>
  {/if}
  {#if aiLabel}
    <span class="item faint" title={t("ai.status.hint")}>
      <span class="spinner" aria-hidden="true"></span>
      {aiLabel}
    </span>
  {/if}

  <span class="spacer"></span>

  {#if counts.crash}
    <button class="item crash-segment" onclick={() => showProblemsOf("crash")} title={t("status.showCrashes")}>
      <Icon name="crash" size={12} />{t("status.crashCount", { count: counts.crash })}
    </button>
  {/if}
  <span class="item counts">
    <button class="item" onclick={() => showProblemsOf("error")} title={t("status.showErrors")} aria-label={t("status.showErrors")}>
      <span class="sev-error"><Icon name="error" size={13} /> {counts.error}</span>
    </button>
    <button class="item" onclick={() => showProblemsOf("warning")} title={t("status.showWarnings")} aria-label={t("status.showWarnings")}>
      <span class="sev-warning"><Icon name="warning" size={13} /> {counts.warning}</span>
    </button>
  </span>
  <span class="history-anchor">
    <button
      class="item bell"
      class:unread={app.toastHistoryUnread > 0}
      aria-label={t("toast.history")}
      title={t("toast.history")}
      aria-expanded={historyOpen}
      onclick={() => (historyOpen = !historyOpen)}
    >
      <Icon name="bell" size={13} />
      {#if app.toastHistoryUnread}<span class="unread-count">{app.toastHistoryUnread}</span>{/if}
    </button>
    {#if historyOpen}<ToastHistory onclose={() => (historyOpen = false)} />{/if}
  </span>
  <button class="item" onclick={checkForUpdates} disabled={update.state !== "idle"} title={t("update.check")}>
    <Icon name="refresh" size={12} />{updateLabel()}
  </button>
  <span class="item faint">v{app.version}</span>
</footer>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 26px;
    padding: 0 10px;
    border-top: 1px solid var(--border);
    background: var(--bg-elev);
    font-size: 12px;
    color: var(--text-muted);
  }
  .status.busy {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .crash-segment {
    align-self: stretch;
    padding: 0 8px !important;
    background: var(--crash-soft) !important;
    color: var(--crash) !important;
    font-weight: 600;
  }
  .item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  button.item {
    border: 0;
    background: none;
    cursor: pointer;
    padding: 0;
    color: inherit;
  }
  button.item:hover {
    color: var(--text);
  }
  .link {
    color: var(--accent) !important;
  }
  .cancel {
    opacity: 0.7;
  }
  .cancel:hover {
    opacity: 1;
  }
  .ok {
    color: var(--ok);
  }
  .spacer {
    flex: 1;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-faint);
  }
  .dot.on {
    background: var(--ok);
  }
  .counts {
    gap: 10px !important;
  }
  .counts span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .history-anchor {
    position: relative;
    display: inline-flex;
  }
  .bell.unread {
    color: var(--text);
  }
  .unread-count {
    font-size: 11px;
    font-weight: 600;
  }
  .spinner {
    width: 10px;
    height: 10px;
    border: 2px solid var(--accent);
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
