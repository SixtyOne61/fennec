<script lang="ts">
  import type { EditorView } from "@codemirror/view";
  import { untrack } from "svelte";
  import { agentViewerTarget } from "../lib/agent";
  import { agentAvailable, askAgent, contextAvailable, copyContext } from "../lib/agentActions";
  import { engineAttached, explainAvailable, explainTarget } from "../lib/explain.svelte";
  import { selectedLines, viewerTargets } from "../lib/explainEntries";
  import type { ExplainTarget } from "../lib/ipc";
  import { t } from "../lib/i18n.svelte";
  import { api } from "../lib/ipc";
  import {
    activateViewerTab,
    app,
    projectRoot,
    closeAllViewerTabs,
    closeOtherViewerTabs,
    closeViewerTab,
    closeViewerTabsToRight,
    moduleEnabled,
    setViewerCursor,
    setViewerFind,
    setViewerPosition,
    showError,
    toggleViewerPin,
  } from "../lib/state.svelte";
  import { activeTab, pathKey, setScroll, type ViewerTab } from "../lib/viewerTabs";
  import type { ViewerBreakpoints } from "../lib/viewerBreakpoints.svelte";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";

  let host: HTMLDivElement | undefined = $state();
  let tabBar: HTMLDivElement | undefined = $state();
  // Only the active tab has a CodeMirror view; the others keep path, line and scroll.
  let view: EditorView | null = null;
  // The breakpoint gutter of `view` (module `debug`, Unreal projects), when loaded.
  let breakpoints: ViewerBreakpoints | null = null;
  // Bumped when a view is created: the gutter follows it.
  let viewSeq = $state(0);
  let loadedPath = "";
  let lastJump = -1;
  let loadSeq = 0;
  let truncated = $state(false);
  let error = $state("");
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  const target = $derived(activeTab(app.viewerTabs));
  const activePath = $derived(app.viewerTabs.active);
  const jump = $derived(app.viewerJump);

  $effect(() => {
    const path = activePath;
    const isJump = jump !== lastJump;
    lastJump = jump;
    if (!host || path == null) return;
    const switching = pathKey(path) !== pathKey(loadedPath);
    // Leaving a tab: remember where it was scrolled to.
    if (switching && view && loadedPath) {
      const from = loadedPath;
      const top = view.scrollDOM.scrollTop;
      untrack(() => (app.viewerTabs = setScroll(app.viewerTabs, from, top)));
    }
    const seq = ++loadSeq;
    void (async () => {
      const cm = await import("../lib/codemirror");
      if (seq !== loadSeq) return;
      const tab = untrack(() => activeTab(app.viewerTabs));
      if (!tab) return;
      if (!switching && view) {
        if (isJump && tab.line) cm.goToLine(view, tab.line, tab.column);
        return;
      }
      try {
        const file = await api.readTextFile(tab.path);
        if (seq !== loadSeq) return;
        error = "";
        truncated = file.truncated;
        dropView();
        // A navigation goes to its line; a tab switch restores the scroll.
        const restore = !isJump && tab.scroll != null ? tab.scroll : null;
        const created = cm.createViewer(host!, tab.path, file.content, restore == null ? tab.line : null, tab.column, onDefinition);
        view = created;
        loadedPath = tab.path;
        viewSeq++;
        if (restore != null) requestAnimationFrame(() => (created.scrollDOM.scrollTop = restore));
      } catch (e) {
        if (seq !== loadSeq) return;
        dropView();
        loadedPath = "";
        truncated = false;
        error = String(e);
      }
    })();
  });

  $effect(() => () => dropView());

  function dropView() {
    breakpoints?.detach();
    breakpoints = null;
    view?.destroy();
    view = null;
  }

  // The breakpoint gutter, while the `debug` module is on in an Unreal project.
  $effect(() => {
    void viewSeq;
    const wanted = moduleEnabled("debug") && app.project?.info.provider === "unreal";
    untrack(() => {
      breakpoints?.detach();
      breakpoints = null;
      if (!wanted || !view) return;
      const v = view;
      const path = loadedPath;
      void import("../lib/viewerBreakpoints.svelte")
        .then((m) => {
          if (view !== v || breakpoints) return;
          breakpoints = m.attachBreakpoints(v, path);
        })
        .catch(showError);
    });
  });

  /** Ctrl+click: go to definition, with the code index loaded on first use. */
  function onDefinition(line: number, lineText: string, column: number) {
    if (!app.index || !loadedPath) return;
    const path = loadedPath;
    void import("../lib/codeNav").then((m) => m.goToDefinition(path, line, lineText, column)).catch(showError);
  }

  /** The whole lines of the selection, `null` when it is empty. */
  function selection(v: EditorView) {
    const sel = v.state.selection.main;
    return selectedLines(sel.anchor, sel.head, (pos) => v.state.doc.lineAt(pos));
  }

  // F12 reads what the cursor is on; Ctrl+Alt+E the selection too.
  $effect(() => {
    setViewerCursor(() => {
      if (!view || !loadedPath) return null;
      const head = view.state.selection.main.head;
      const line = view.state.doc.lineAt(head);
      return { path: loadedPath, line: line.number, lineText: line.text, column: head - line.from, selection: selection(view) };
    });
    return () => setViewerCursor(null);
  });

  // Ctrl+F before clicking in the code: App.svelte asks for the find bar here.
  $effect(() => {
    setViewerFind(() => {
      if (!view) return false;
      const v = view;
      void import("../lib/codemirror").then((cm) => cm.openFind(v));
      return true;
    });
    return () => setViewerFind(null);
  });

  // A modal (Go to file, the palette, a picker, Settings…) closes the find bar.
  const modalOpen = $derived(
    app.paletteOpen || app.quickOpen || app.symbolSearch || app.outlineOpen || app.settingsOpen ||
      !!app.definitionPicker || !!app.locationPicker || !!app.attachPicker || !!app.picker,
  );
  $effect(() => {
    if (!modalOpen) return;
    untrack(() => {
      const v = view;
      if (v) void import("../lib/codemirror").then((cm) => cm.closeFind(v));
    });
  });

  /**
   * The line the user is looking at, recorded in the navigation history when
   * they leave: the cursor line if it is on screen, else the middle line
   * (`goToLine` centers its line, so going back shows the same view).
   */
  function visibleLine(v: EditorView): number {
    const top = v.scrollDOM.getBoundingClientRect().top - v.documentTop;
    const bottom = top + v.scrollDOM.clientHeight;
    const first = v.lineBlockAtHeight(top).from;
    const last = v.lineBlockAtHeight(bottom).to;
    const head = v.state.selection.main.head;
    const pos = head >= first && head <= last ? head : v.lineBlockAtHeight((top + bottom) / 2).from;
    return v.state.doc.lineAt(pos).number;
  }

  $effect(() => {
    setViewerPosition(() => (view && loadedPath ? { path: loadedPath, line: visibleLine(view) } : null));
    return () => setViewerPosition(null);
  });

  // Keep the active tab visible when the bar overflows.
  $effect(() => {
    void activePath;
    tabBar?.querySelector(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
  });

  function external() {
    if (target) api.openExternal(target.path, target.line, target.column).catch(showError);
  }

  function fileName(path: string) {
    return path.replace(/\\/g, "/").split("/").pop() ?? path;
  }

  function onMiddle(e: MouseEvent, path: string) {
    if (e.button === 1) {
      e.preventDefault();
      closeViewerTab(path);
    }
  }

  function openTabMenu(e: MouseEvent, tab: ViewerTab) {
    e.preventDefault();
    const path = tab.path;
    const items: MenuItem[] = [
      { label: t("viewer.closeTab"), run: () => closeViewerTab(path) },
      { label: t("viewer.closeOthers"), run: () => closeOtherViewerTabs(path) },
      { label: t("viewer.closeToRight"), run: () => closeViewerTabsToRight(path) },
      { label: t("viewer.closeAll"), run: () => closeAllViewerTabs() },
      { label: t(tab.pinned ? "viewer.unpin" : "viewer.pin"), run: () => toggleViewerPin(path) },
      { label: t("viewer.copyPath"), run: () => navigator.clipboard.writeText(path).catch(showError) },
    ];
    menu = { x: e.clientX, y: e.clientY, items };
  }

  const MENU_LABEL: Record<ExplainTarget["kind"], string> = {
    selection: "explain.menu.selection",
    symbol: "explain.menu.symbol",
    file: "explain.menu.file",
    error: "explain.thisError",
    // Not in the viewer's menu: questions are asked from the Search view.
    question: "search.ask",
  };

  /**
   * Right-click in the code: "Explain the selection" when text is selected,
   * "Explain this symbol" (the definition at the clicked line, or the one
   * around it) and "Explain this file" while the `ai` module is on (engine
   * headers too while they are attached), and Copy when text is selected.
   * Then, for the selection or else the symbol, "Ask the external agent"
   * (when one is configured) and "Copy context", with or without the `ai`
   * module. Last, "Toggle breakpoint" on the clicked line in a C++ file
   * while the `debug` module is on. With none of them the webview's own
   * menu stays.
   */
  function openCodeMenu(e: MouseEvent) {
    if (!view || !loadedPath) return;
    const v = view;
    const pos = v.posAtCoords({ x: e.clientX, y: e.clientY }) ?? v.state.selection.main.head;
    const line = v.state.doc.lineAt(pos).number;
    const targets = contextAvailable() ? viewerTargets(projectRoot(), loadedPath, line, { selection: selection(v), engine: engineAttached() }) : [];
    const explained = explainAvailable() ? targets : [];
    const items: MenuItem[] = explained.map((target) => ({ label: t(MENU_LABEL[target.kind]), run: () => explainTarget(target) }));
    const handed = agentViewerTarget(targets);
    if (handed) {
      if (agentAvailable()) items.push({ label: t("agent.ask"), run: () => askAgent(handed) });
      items.push({ label: t("agent.copyContext"), run: () => copyContext(handed) });
    }
    // Module `debug`: last, on the clicked line.
    const bp = breakpoints;
    if (bp?.available()) items.push({ label: t("action.toggle_breakpoint"), run: () => bp.toggle(line) });
    if (items.length === 0) return;
    const sel = v.state.selection.main;
    if (!sel.empty) {
      // After "Explain the selection", which comes first.
      const text = v.state.sliceDoc(sel.from, sel.to);
      const at = explained[0]?.kind === "selection" ? 1 : 0;
      items.splice(at, 0, { label: t("viewer.copy"), run: () => navigator.clipboard.writeText(text).catch(showError) });
    }
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, items };
  }
</script>

<section class="viewer">
  <div class="tabs" role="tablist" aria-label={t("viewer.tabs")} bind:this={tabBar}>
    {#each app.viewerTabs.tabs as tab (tab.path)}
      {@const active = tab.path === activePath}
      <div class="tab" class:active class:pinned={tab.pinned} role="presentation" oncontextmenu={(e) => openTabMenu(e, tab)}>
        <button role="tab" class="name" aria-selected={active} title={tab.path}
          onclick={() => activateViewerTab(tab.path)}
          onmousedown={(e) => e.button === 1 && e.preventDefault()}
          onauxclick={(e) => onMiddle(e, tab.path)}>
          {fileName(tab.path)}
        </button>
        <button class="tab-btn pin" aria-label={t(tab.pinned ? "viewer.unpin" : "viewer.pin")} title={t(tab.pinned ? "viewer.unpin" : "viewer.pin")}
          aria-pressed={tab.pinned} onclick={() => toggleViewerPin(tab.path)}><Icon name="pin" size={12} /></button>
        <button class="tab-btn close" aria-label={t("viewer.close")} title={t("viewer.close")}
          onclick={() => closeViewerTab(tab.path)}><Icon name="x" size={12} /></button>
      </div>
    {/each}
  </div>
  <div class="bar">
    <Icon name="file" size={14} />
    {#if target}
      <span class="path mono" title={target.path}>{target.path}{target.line ? `:${target.line}` : ""}</span>
    {/if}
    <span class="tag">{t("viewer.readOnly")}</span>
    {#if truncated}<span class="sev-warning">{t("viewer.truncated")}</span>{/if}
    <span class="spacer"></span>
    <button class="btn ghost" onclick={external}><Icon name="external" size={14} />{t("viewer.openExternal")}</button>
  </div>
  {#if error === "binary file" && target}
    <!-- Caught when reading (NUL bytes): extensions the tree knows never get here. -->
    <div class="binary">
      <p class="muted">{t("files.binary")}</p>
      <button class="btn" onclick={() => api.revealInExplorer(target.path).catch(showError)}>{t("files.revealInExplorer")}</button>
    </div>
  {:else if error}<p class="sev-error err">{error}</p>{/if}
  <div class="host" class:hidden={!!error} bind:this={host} oncontextmenu={openCodeMenu} role="presentation"></div>
</section>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .viewer {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    background: var(--bg-elev);
  }
  .tabs {
    flex: none;
    display: flex;
    overflow-x: auto;
    scrollbar-width: thin;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
  .tab {
    flex: none;
    display: flex;
    align-items: center;
    max-width: 240px;
    border-right: 1px solid var(--border);
    border-bottom: 2px solid transparent;
    color: var(--text-muted);
  }
  .tab:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .tab.active {
    background: var(--bg-elev);
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    padding: 6px 4px 5px 10px;
    cursor: pointer;
  }
  .tab-btn {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    margin-right: 2px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-faint);
    cursor: pointer;
  }
  .tab-btn:hover {
    background: var(--bg-active);
    color: var(--text);
  }
  /* The pin shows on hover, or always once pinned. */
  .pin {
    visibility: hidden;
  }
  .tab:hover .pin,
  .tab:focus-within .pin,
  .tab.pinned .pin {
    visibility: visible;
  }
  .tab.pinned .pin {
    color: var(--accent);
  }
  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    min-width: 0;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .tag {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-faint);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
  }
  .spacer {
    flex: 1;
  }
  .host {
    flex: 1;
    min-height: 0;
    /* clip, not hidden: focusing the find field must never scroll this box sideways. */
    overflow: clip;
  }
  .host.hidden {
    display: none;
  }
  .err {
    margin: 8px 12px;
  }
  .binary {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
  }
  .binary p {
    margin: 0;
  }
</style>
