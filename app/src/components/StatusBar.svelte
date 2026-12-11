<script lang="ts">
  import { enableRemoteInProject } from "../lib/actions.svelte";
  import { stopAiServers } from "../lib/aiActions";
  import { t } from "../lib/i18n.svelte";
  import { app, problems, showError, showProblemsOf } from "../lib/state.svelte";
  import { runtimeLabel, semanticLabel, statusLabel } from "../lib/aiInstall";
  import { api } from "../lib/ipc";
  import Icon from "./Icon.svelte";
  import ToastHistory from "./ToastHistory.svelte";
  import { checkForUpdates, update, updateLabel, updateShown } from "../lib/update.svelte";
  import { STATUS_PRIORITY, statusModes, type StatusItemId, type StatusMode } from "../lib/statusBar";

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

  const editorText = $derived(
    app.editor.running ? (app.editor.external ? t("status.editorExternal") : t("status.editorRunning")) : t("status.noEditor"),
  );
  /** What the editor connection item says, if anything. */
  const connection = $derived.by(() => {
    if (!isUnreal || !app.editor.running) return null;
    if (app.editor.connected) return "connected" as const;
    if (app.editor.discoveryError) return "unavailable" as const;
    if (app.editor.external && !app.remoteEnabledInProject) return "enable" as const;
    return null;
  });
  const connectionText = $derived(
    connection === "connected"
      ? t("status.editorConnected")
      : connection === "unavailable"
        ? t("status.discoveryUnavailable")
        : connection === "enable"
          ? t("status.enableRemote")
          : "",
  );
  const aiText = $derived([aiRuntime?.text, aiLabel].filter(Boolean).join(" · "));
  const updateTitle = $derived(`${updateLabel()} — ${t("update.version", { version: app.version })}`);

  // ---- Priorities: the items that give way when the bar is too narrow.

  /** The collapsible items present now. */
  const present = $derived<StatusItemId[]>(
    STATUS_PRIORITY.filter((id) => {
      if (id === "update") return updateShown();
      if (id === "engine") return !!(engineLabel && app.index?.engine);
      if (id === "index") return !!(indexLabel && app.index);
      if (id === "semantic") return !!semantic;
      if (id === "ai") return !!(aiRuntime || aiLabel);
      return isUnreal;
    }),
  );

  /** Measured widths (px): `state` and `fixed` (never give way), `<id>:full`, `<id>:icon`. */
  const widths: Record<string, number> = $state({});
  let barWidth = $state(0);
  const GAP = 14;
  const PADDING = 20;
  const ICON_GUESS = 24;

  const modes = $derived.by((): Partial<Record<StatusItemId, StatusMode>> => {
    // Not measured yet: everything in full (measured on the first frame).
    if (!barWidth) return {};
    const fixed = (widths.state ?? 0) + (widths.fixed ?? 0) + 2 * GAP;
    // A full width never measured counts as 0: the item shows in full once, is measured, then gives way if needed.
    const items = present.map((id) => ({
      id,
      full: (widths[`${id}:full`] ?? 0) + GAP,
      icon: (widths[`${id}:icon`] ?? ICON_GUESS) + GAP,
    }));
    return statusModes(barWidth - PADDING, fixed, items);
  });
  const mode = (id: StatusItemId): StatusMode => modes[id] ?? "full";

  // One observer for the bar and its items: no polling. A full width is
  // kept once the item collapses, to know when it fits again.
  const observer = new ResizeObserver((entries) => {
    for (const e of entries) {
      const key = (e.target as HTMLElement).dataset.measure;
      if (key) widths[key] = Math.ceil(e.borderBoxSize[0]?.inlineSize ?? (e.target as HTMLElement).offsetWidth);
    }
  });
  function measure(node: HTMLElement, key: string) {
    node.dataset.measure = key;
    observer.observe(node);
    return {
      update(k: string) {
        node.dataset.measure = k;
        widths[k] = node.offsetWidth;
      },
      destroy() {
        observer.unobserve(node);
      },
    };
  }
  $effect(() => () => observer.disconnect());
</script>

<footer class="status" class:busy={app.build.running || editorLoading} bind:clientWidth={barWidth}>
  <span class="group" use:measure={"state"}>
    {#if DebugStatusItem && !app.build.running}
      <!-- A debug session says its own state: running, paused at file:line. -->
      {#await DebugStatusItem then m}<m.default />{/await}
    {:else}
      <span class="item">
        {#if app.build.running || editorLoading}<span class="spinner" aria-hidden="true"></span>{/if}
        {stateLabel}
      </span>
    {/if}
  </span>

  {#if isUnreal && mode("editor") !== "hidden"}
    {@const m = mode("editor")}
    <span class="group" use:measure={`editor:${m}`}>
      {#if m === "full"}
        <span class="item" title={app.editor.external ? t("status.editorExternal") : ""}>
          <span class="dot" class:on={app.editor.running}></span>
          {editorText}
        </span>
      {:else}
        <span class="item" title={[editorText, connectionText].filter(Boolean).join(" · ")}>
          <span class="dot" class:on={app.editor.running}></span>
        </span>
      {/if}
      {#if connection === "connected"}
        <span class="item ok" title={t("status.editorConnected")}><Icon name="plug" size={13} />{#if m === "full"}{t("status.editorConnected")}{/if}</span>
      {:else if connection === "unavailable"}
        <span class="item faint" title={t("status.discoveryUnavailableHint", { error: app.editor.discoveryError ?? "" })}>
          <Icon name="plug" size={13} />{#if m === "full"}{t("status.discoveryUnavailable")}{/if}
        </span>
      {:else if connection === "enable"}
        <button class="item link" onclick={enableRemoteInProject} title={t("status.editorNotConnected")} aria-label={t("status.enableRemote")}>
          <Icon name="plug" size={13} />{#if m === "full"}{t("status.enableRemote")}{/if}
        </button>
      {/if}
    </span>
  {/if}

  {#if indexLabel && app.index && mode("index") !== "hidden"}
    {@const m = mode("index")}
    <span class="group" use:measure={`index:${m}`}>
      <span class="item faint" title={m === "full" ? t("status.indexHint") : `${indexLabel} — ${t("status.indexHint")}`}>
        {#if app.index.state === "indexing"}<span class="spinner" aria-hidden="true"></span>{:else if m === "icon"}<Icon name="files" size={13} />{/if}
        {#if m === "full"}{indexLabel}{/if}
      </span>
    </span>
  {/if}
  {#if engineLabel && app.index?.engine && mode("engine") !== "hidden"}
    {@const m = mode("engine")}
    <span class="group" use:measure={`engine:${m}`}>
      <span class="item faint" title={m === "full" ? t("status.engineHint") : `${engineLabel} — ${t("status.engineHint")}`}>
        {#if app.index.engine.state === "indexing"}<span class="spinner" aria-hidden="true"></span>{:else if m === "icon"}<Icon name="gear" size={13} />{/if}
        {#if m === "full"}{engineLabel}{/if}
      </span>
    </span>
  {/if}

  {#if semantic && mode("semantic") !== "hidden"}
    {@const m = mode("semantic")}
    <span class="group" use:measure={`semantic:${m}`}>
      {#if semantic.prepare}
        <button
          class="item link"
          class:sev-error={!!semantic.error}
          onclick={() => api.semanticPrepare().catch(showError)}
          title={m === "full" ? (semantic.error ?? t("semantic.prepareHint")) : `${semantic.text} — ${semantic.error ?? t("semantic.prepareHint")}`}
          aria-label={semantic.text}
        >
          {#if m === "icon"}<Icon name="search" size={13} />{:else}{semantic.text}{/if}
        </button>
      {:else}
        <span class="item faint" title={m === "full" ? t("semantic.hint") : `${semantic.text} — ${t("semantic.hint")}`}>
          {#if semantic.busy}<span class="spinner" aria-hidden="true"></span>{:else if m === "icon"}<Icon name="search" size={13} />{/if}
          {#if m === "full"}{semantic.text}{/if}
          {#if semantic.cancel}
            <button class="item cancel" onclick={() => api.semanticCancel().catch(showError)} title={t("semantic.cancel")} aria-label={t("semantic.cancel")}>
              <Icon name="x" size={11} />
            </button>
          {/if}
        </span>
      {/if}
    </span>
  {/if}

  {#if (aiRuntime || aiLabel) && mode("ai") !== "hidden"}
    {@const m = mode("ai")}
    <span class="group" use:measure={`ai:${m}`}>
      {#if aiRuntime}
        {@const hint = aiRuntime.error ?? (aiRuntime.loading ? t("ai.runtime.hint") : t("ai.runtime.readyHint"))}
        <span class="item" class:faint={!aiRuntime.error} class:sev-error={!!aiRuntime.error} title={m === "full" ? hint : `${aiText} — ${hint}`}>
          {#if aiRuntime.loading}<span class="spinner" aria-hidden="true"></span>{:else if !aiRuntime.error}<span class="dot on" aria-hidden="true"></span>{:else if m === "icon"}<Icon name="sparkles" size={13} />{/if}
          {#if m === "full"}{aiRuntime.text}{/if}
          {#if aiRuntime.stoppable}
            <button class="item cancel" onclick={stopAiServers} title={t("ai.runtime.stop")} aria-label={t("ai.runtime.stop")}>
              <Icon name="x" size={11} />
            </button>
          {/if}
        </span>
      {/if}
      {#if aiLabel && (m === "full" || !aiRuntime)}
        <span class="item faint" title={m === "full" ? t("ai.status.hint") : `${aiText} — ${t("ai.status.hint")}`}>
          <span class="spinner" aria-hidden="true"></span>
          {#if m === "full"}{aiLabel}{/if}
        </span>
      {/if}
    </span>
  {/if}

  <span class="spacer"></span>

  <!-- Never give way: the crash segment, the counters and the bell. -->
  <span class="group fixed" use:measure={"fixed"}>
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
  </span>
  <!-- Only while a check runs or found an update ("Check for updates" is in the palette); the version is in its tooltip and in Settings. -->
  {#if updateShown() && mode("update") !== "hidden"}
    {@const m = mode("update")}
    <span class="group" use:measure={`update:${m}`}>
      <button class="item" class:link={update.available != null && update.state === "idle"} onclick={checkForUpdates} disabled={update.state !== "idle"} title={updateTitle} aria-label={updateLabel()}>
        {#if update.state !== "idle"}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="refresh" size={12} />{/if}
        {#if m === "full"}{updateLabel()}{/if}
      </button>
    </span>
  {/if}
</footer>

<style>
  .status {
    display: flex;
    overflow: hidden;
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
  .group {
    display: inline-flex;
    align-items: center;
    gap: 14px;
    flex-shrink: 0;
    align-self: stretch;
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
