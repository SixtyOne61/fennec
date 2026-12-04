<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { pickProjectFileForPlainFolder } from "../lib/actions.svelte";
  import { clampSidebarWidth, clampSplit } from "../lib/layout";
  import { app, persistLayout } from "../lib/state.svelte";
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
  // The sidebar (tree...) is loaded the first time it is shown, then kept.
  const sidebarShown = $derived(app.layout.sidebarVisible);
  let Sidebar: Promise<typeof import("./Sidebar.svelte")> | null = $state(null);
  $effect(() => {
    if (sidebarShown && !Sidebar) Sidebar = import("./Sidebar.svelte");
  });
  const CleanDialog = $derived(app.cleanOpen ? import("../modules/unreal/CleanDialog.svelte") : null);

  let dragging = false;
  let draggingSidebar = false;

  // Remember the layout and viewer tabs per project whenever they change.
  $effect(() => {
    void app.tab;
    void $state.snapshot(app.layout);
    void app.viewerTabs;
    persistLayout();
  });

  function startDrag(e: PointerEvent) {
    dragging = true;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  }
  function onDrag(e: PointerEvent) {
    if (!dragging) return;
    const box = (e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect();
    app.layout.viewerSplit = clampSplit(((e.clientY - box.top) / box.height) * 100);
  }
  function startSidebarDrag(e: PointerEvent) {
    draggingSidebar = true;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  }
  function onSidebarDrag(e: PointerEvent) {
    if (!draggingSidebar) return;
    const box = (e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect();
    // Leave the right column at least 320 px.
    app.layout.sidebarWidth = clampSidebarWidth(Math.min(e.clientX - box.left, box.width - 320));
  }
</script>

<div class="workspace">
  <Toolbar />
  <div class="body" style:grid-template-columns={sidebarShown ? `min(${app.layout.sidebarWidth}px, calc(100% - 325px)) 5px minmax(0, 1fr)` : "minmax(0, 1fr)"}>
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
        onpointerdown={startSidebarDrag}
        onpointermove={onSidebarDrag}
        onpointerup={() => (draggingSidebar = false)}
      ></div>
    {/if}
    <div class="main" style:grid-template-rows={hasViewer ? `${app.layout.viewerSplit}% 5px 1fr` : "1fr"}>
      {#if hasViewer && FileViewer}
        {#await FileViewer then m}
          <m.default />
        {/await}
        <div
          class="divider"
          role="separator"
          aria-orientation="horizontal"
          onpointerdown={startDrag}
          onpointermove={onDrag}
          onpointerup={() => (dragging = false)}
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
