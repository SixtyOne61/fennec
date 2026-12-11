<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import type { Pane } from "../lib/ipc";
  import { app, moduleEnabled, noteTabShown, problems, showTab, toggleBottomPanel, type Tab } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import { tabsFor } from "../lib/tabs";
  import Console from "./Console.svelte";
  import Problems from "./Problems.svelte";

  const tabs = $derived<Tab[]>(tabsFor(app.project?.info.provider, moduleEnabled("debug")));

  const counts = $derived.by(() => {
    let crash = 0, error = 0, warning = 0;
    for (const p of problems.values()) {
      if (p.diagnostic.severity === "crash") crash++;
      else if (p.diagnostic.severity === "error") error++;
      else if (p.diagnostic.severity === "warning") warning++;
    }
    return { crash, error, warning };
  });

  const consoleTabs = $derived(tabs.filter((x): x is Pane => x !== "problems"));
  /** Module `debug`: the Debug panel's header (session state, why it stopped). */
  const hasDebug = $derived(consoleTabs.includes("debug"));
  const DebugHeader = $derived(hasDebug ? import("../modules/debug/DebugHeader.svelte") : null);

  const collapsed = $derived(app.layout.bottomCollapsed);

  // Showing a tab marks its activity as seen (not while the panel is collapsed).
  $effect(() => {
    if (collapsed) return;
    const tab = app.tab;
    if (app.activity[tab]) app.activity[tab] = false;
    noteTabShown(tab);
  });

  const running = (tab: Tab) =>
    (tab === "build" && app.build.running) ||
    (tab === "run" && app.run.running) ||
    (tab === "editor" && app.editor.running) ||
    (tab === "debug" && app.debugPhase !== "none");
</script>

<section class="panel" class:collapsed>
  <div class="tabs" role="tablist">
    {#each tabs as tab (tab)}
      <!-- A click on a tab of a collapsed panel opens it. -->
      <button role="tab" class="tab" aria-selected={app.tab === tab && !collapsed} onclick={() => showTab(tab)}>
        {#if running(tab)}<span class="live" aria-hidden="true"></span>{/if}
        {t(`pane.${tab}`)}
        {#if app.activity[tab] && (app.tab !== tab || collapsed)}<span class="activity" title={t("pane.newActivity")}></span>{/if}
        {#if tab === "problems"}
          {#if counts.crash}<span class="badge crash">{counts.crash}</span>{/if}
          {#if counts.error}<span class="badge error">{counts.error}</span>{/if}
          {#if counts.warning}<span class="badge warning">{counts.warning}</span>{/if}
        {/if}
      </button>
    {/each}
    <span class="spacer"></span>
    <button
      class="btn ghost icon collapse"
      onclick={toggleBottomPanel}
      title={t(collapsed ? "pane.expand" : "pane.collapse") + (app.keybindings.toggle_bottom_panel ? ` (${app.keybindings.toggle_bottom_panel})` : "")}
      aria-label={t(collapsed ? "pane.expand" : "pane.collapse")}
      aria-expanded={!collapsed}
    >
      <Icon name={collapsed ? "up" : "down"} size={14} />
    </button>
  </div>
  <div class="content" aria-hidden={collapsed}>
    <!-- Problems and the consoles stay mounted: unfolded rows, filters, search and scroll survive tab switches. -->
    <div class="pane" class:hidden={app.tab !== "problems"} role="tabpanel" aria-hidden={app.tab !== "problems"}>
      <Problems active={app.tab === "problems" && !collapsed} />
    </div>
    {#each consoleTabs as pane (pane)}
      <div class="pane" class:hidden={app.tab !== pane} role="tabpanel" aria-hidden={app.tab !== pane}>
        {#if pane === "debug" && DebugHeader}
          <div class="stack">
            {#await DebugHeader then m}<m.default />{/await}
            <div class="fill"><Console {pane} /></div>
          </div>
        {:else}
          <Console {pane} />
        {/if}
      </div>
    {/each}
  </div>
</section>

<style>
  .panel {
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
    background: var(--bg-sunken);
  }
  /* Collapsed: the tab bar only. The content keeps its scroll (visibility, height 0). */
  .panel.collapsed {
    grid-template-rows: auto 0;
    align-self: end;
  }
  .panel.collapsed .content {
    visibility: hidden;
    overflow: hidden;
  }
  .spacer {
    flex: 1;
  }
  .collapse {
    align-self: center;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 8px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    padding: 8px 12px 7px;
    border-bottom: 2px solid transparent;
    color: var(--text-muted);
    cursor: pointer;
    font-weight: 500;
  }
  .tab:hover {
    color: var(--text);
  }
  .tab[aria-selected="true"] {
    color: var(--text);
    border-bottom-color: var(--accent);
  }
  .live {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
    animation: pulse 1.4s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .content {
    min-height: 0;
    position: relative;
  }
  .pane {
    position: absolute;
    inset: 0;
  }
  .stack {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  .fill {
    flex: 1;
    min-height: 0;
    position: relative;
  }
  /* visibility, not display: keeps the scroll position and the measured height. */
  .pane.hidden {
    visibility: hidden;
  }
  .activity {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
