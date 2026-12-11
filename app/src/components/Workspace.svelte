<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { pickProjectFileForPlainFolder } from "../lib/actions.svelte";
  import { explanation, explanationsOn, resetExplanation } from "../lib/explain.svelte";
  import {
    DEFAULT_AI_PANEL_WIDTH,
    DEFAULT_DEBUG_PANEL_WIDTH,
    DEFAULT_SIDEBAR_WIDTH,
    DIVIDER_WIDTH,
    type SideColumn,
    type SideWidths,
    clampAiPanelWidth,
    clampDebugPanelWidth,
    clampSidebarWidth,
    clampSplit,
    dragMaxWidth,
    sideColumnWidths,
  } from "../lib/layout";
  import { app, moduleEnabled, persistLayout, projectRoot, toggleBottomPanel } from "../lib/state.svelte";
  import BottomPanel from "./BottomPanel.svelte";
  import Icon from "./Icon.svelte";
  import StatusBar from "./StatusBar.svelte";
  import Toolbar from "./Toolbar.svelte";

  // The viewer (CodeMirror) is loaded only when a file is opened.
  // When the last tab closes, the bottom panel takes the whole column.
  // Depend on "is a file open", not on the target: a new promise per click
  // re-ran the {#await} and blanked the viewer (flicker).
  const hasViewer = $derived(app.viewerTabs.tabs.length > 0);
  const FileViewer = $derived(hasViewer ? import("./FileViewer.svelte") : null);
  // The AI panel on the right, while the module and its Explanations option
  // are on; with the option off, only to offer turning it on after an "Explain".
  const offering = $derived(moduleEnabled("ai") && (explanation.s.status === "off" || explanation.s.status === "waitingModel"));
  const aiShown = $derived(app.layout.aiPanelOpen && (explanationsOn() || offering));
  let AiPanel: Promise<typeof import("./AiPanel.svelte")> | null = $state(null);
  $effect(() => {
    if (aiShown && !AiPanel) AiPanel = import("./AiPanel.svelte");
  });
  // The Debug panel (module `debug`) on the far right, during a debug session.
  const debugShown = $derived(app.layout.debugPanelOpen && moduleEnabled("debug") && app.debugPhase !== "none");
  const DebugPanel = $derived(debugShown ? import("../modules/debug/DebugPanel.svelte") : null);

  // The side columns share the width with the middle one: their saved widths
  // give way on a narrow window (0 until `.body` is measured).
  let bodyWidth = $state(0);
  const savedWidths: SideWidths = $derived({
    sidebar: app.layout.sidebarVisible ? app.layout.sidebarWidth : null,
    ai: aiShown ? app.layout.aiPanelWidth : null,
    debug: debugShown ? app.layout.debugPanelWidth : null,
  });
  const widths = $derived(bodyWidth > 0 ? sideColumnWidths(bodyWidth, savedWidths) : savedWidths);
  const gridColumns = $derived(
    [
      widths.sidebar !== null && `${widths.sidebar}px ${DIVIDER_WIDTH}px`,
      "minmax(0, 1fr)",
      widths.ai !== null && `${DIVIDER_WIDTH}px ${widths.ai}px`,
      widths.debug !== null && `${DIVIDER_WIDTH}px ${widths.debug}px`,
    ]
      .filter(Boolean)
      .join(" "),
  );
  // The sidebar (tree...) is loaded the first time it is shown, then kept.
  // It can be left out while the window is too narrow (see `widths`).
  const sidebarShown = $derived(widths.sidebar !== null);
  let Sidebar: Promise<typeof import("./Sidebar.svelte")> | null = $state(null);
  $effect(() => {
    if (sidebarShown && !Sidebar) Sidebar = import("./Sidebar.svelte");
  });
  // Nothing is kept when the project closes or another one opens.
  $effect(() => {
    void projectRoot();
    return () => resetExplanation();
  });
  const cleanOpen = $derived(app.modal?.kind === "clean");
  const CleanDialog = $derived(cleanOpen ? import("../modules/unreal/CleanDialog.svelte") : null);

  // Remember the layout and viewer tabs per project whenever they change.
  $effect(() => {
    void app.tab;
    void $state.snapshot(app.layout);
    void app.viewerTabs;
    persistLayout();
  });

  // One divider dragged at a time: the viewer split or a side column.
  type Drag = "split" | SideColumn;
  let dragging: Drag | null = null;
  /** Where the split drag started: a double-click's jitter is not a drag. */
  let dragStartY = 0;

  function startDrag(which: Drag, e: PointerEvent) {
    dragging = which;
    dragStartY = e.clientY;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  /** Also on `pointercancel` and `lostpointercapture`: an Alt+Tab mid-drag must not leave it stuck. */
  function endDrag() {
    dragging = null;
  }
  function onDrag(e: PointerEvent) {
    if (!dragging) return;
    const box = (e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect();
    if (dragging === "split") {
      // Dragging the divider of a collapsed panel opens it at the new split.
      if (Math.abs(e.clientY - dragStartY) < 4) return;
      app.layout.bottomCollapsed = false;
      app.layout.viewerSplit = clampSplit(((e.clientY - box.top) / box.height) * 100);
      return;
    }
    // Each column gets at most what the other shown columns leave the code.
    const max = dragMaxWidth(box.width, widths, dragging);
    if (dragging === "sidebar") {
      app.layout.sidebarWidth = clampSidebarWidth(Math.min(e.clientX - box.left, max));
    } else if (dragging === "ai") {
      // The Debug panel, when shown, is right of the AI panel.
      const right = box.right - (widths.debug !== null ? widths.debug + DIVIDER_WIDTH : 0);
      app.layout.aiPanelWidth = clampAiPanelWidth(Math.min(right - e.clientX, max));
    } else {
      app.layout.debugPanelWidth = clampDebugPanelWidth(Math.min(box.right - e.clientX, max));
    }
  }
  // A collapsed bottom panel keeps its tab bar; the viewer takes the rest.
  const collapsed = $derived(app.layout.bottomCollapsed && !app.plainRoot);
  const mainRows = $derived(
    hasViewer ? (collapsed ? "minmax(0, 1fr) 5px auto" : `${app.layout.viewerSplit}% 5px 1fr`) : "1fr",
  );

  /** Double-click on a side divider: back to the default width. The split's collapses the bottom panel. */
  function resetDivider(which: SideColumn) {
    if (which === "sidebar") app.layout.sidebarWidth = DEFAULT_SIDEBAR_WIDTH;
    else if (which === "ai") app.layout.aiPanelWidth = DEFAULT_AI_PANEL_WIDTH;
    else app.layout.debugPanelWidth = DEFAULT_DEBUG_PANEL_WIDTH;
  }
</script>

<div class="workspace">
  <Toolbar />
  <div class="body" bind:clientWidth={bodyWidth} style:grid-template-columns={gridColumns}>
    {#if sidebarShown}
      <div class="sidebar-slot">
        {#if Sidebar}
          {#await Sidebar then m}<m.default />{/await}
        {/if}
      </div>
      <div
        class="vdivider"
        role="separator"
        aria-orientation="vertical"
        onpointerdown={(e) => startDrag("sidebar", e)}
        onpointermove={onDrag}
        onpointerup={endDrag}
        onpointercancel={endDrag}
        onlostpointercapture={endDrag}
        ondblclick={() => resetDivider("sidebar")}
      ></div>
    {/if}
    <div class="main" style:grid-template-rows={mainRows}>
      {#if hasViewer && FileViewer}
        {#await FileViewer then m}
          <m.default />
        {/await}
        <div
          class="divider"
          role="separator"
          aria-orientation="horizontal"
          onpointerdown={(e) => startDrag("split", e)}
          onpointermove={onDrag}
          onpointerup={endDrag}
          onpointercancel={endDrag}
          onlostpointercapture={endDrag}
          ondblclick={toggleBottomPanel}
          title={t("pane.dividerHint")}
        ></div>
      {/if}
      {#if app.plainRoot}
        <div class="plain">
          <div class="banner" role="status">
            <Icon name="info" size={18} />
            <div>
              <h2>{t("plain.title")}</h2>
              <p class="muted">{t("plain.hint")}</p>
              <p class="mono faint">{app.plainRoot}</p>
              <button class="btn primary" onclick={pickProjectFileForPlainFolder}><Icon name="file" />{t("plain.pick")}</button>
            </div>
          </div>
        </div>
      {:else}
        <BottomPanel />
      {/if}
    </div>
    {#if aiShown}
      <div
        class="vdivider"
        role="separator"
        aria-orientation="vertical"
        onpointerdown={(e) => startDrag("ai", e)}
        onpointermove={onDrag}
        onpointerup={endDrag}
        onpointercancel={endDrag}
        onlostpointercapture={endDrag}
        ondblclick={() => resetDivider("ai")}
      ></div>
      <div class="ai-slot">
        {#if AiPanel}
          {#await AiPanel then m}<m.default />{/await}
        {/if}
      </div>
    {/if}
    {#if debugShown}
      <div
        class="vdivider"
        role="separator"
        aria-orientation="vertical"
        onpointerdown={(e) => startDrag("debug", e)}
        onpointermove={onDrag}
        onpointerup={endDrag}
        onpointercancel={endDrag}
        onlostpointercapture={endDrag}
        ondblclick={() => resetDivider("debug")}
      ></div>
      <div class="debug-slot">
        {#if DebugPanel}
          {#await DebugPanel then m}<m.default />{/await}
        {/if}
      </div>
    {/if}
  </div>
  <StatusBar />
</div>

{#if CleanDialog}
  {#await CleanDialog then m}<m.default />{/await}
{/if}

<style>
  .workspace {
    height: 100%;
    display: grid;
    grid-template-rows: auto 1fr auto;
  }
  .body {
    display: grid;
    min-height: 0;
  }
  .sidebar-slot {
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    background: var(--bg-elev);
  }
  .ai-slot,
  .debug-slot {
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .vdivider {
    cursor: col-resize;
    background: var(--border);
    border-left: 2px solid var(--bg);
    border-right: 2px solid var(--bg);
  }
  .vdivider:hover {
    background: var(--accent);
  }
  .main {
    display: grid;
    /* One column held to the slot: a wide child must not push the layout right. */
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    min-width: 0;
  }
  .divider {
    cursor: row-resize;
    background: var(--border);
    border-top: 2px solid var(--bg);
    border-bottom: 2px solid var(--bg);
  }
  .divider:hover {
    background: var(--accent);
  }
  .plain {
    padding: 40px;
  }
  .banner {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    max-width: 640px;
    padding: 16px 20px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-left: 4px solid var(--info);
    border-radius: 8px;
  }
  .banner h2 {
    margin: 0 0 6px;
    font-size: 15px;
  }
  .banner p {
    margin: 0 0 8px;
  }
</style>
