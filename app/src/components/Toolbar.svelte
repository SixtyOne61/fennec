<script lang="ts">
  import { actionTitle, build, requestCloseProject, debugPlay, debugging, isEnabled, openAttachPicker, play, stop, toggleSidebar } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { overlays } from "../lib/overlays";
  import { app, moduleEnabled, openModal } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import SelectionPicker from "./SelectionPicker.svelte";

  const info = $derived(app.project?.info);
  const isUnreal = $derived(info?.provider === "unreal");
  /** Module `debug`: the Debug button beside Play. */
  const showDebug = $derived(isUnreal && moduleEnabled("debug"));
  const UnrealMenu = $derived(isUnreal ? import("../modules/unreal/UnrealMenu.svelte") : null);
  /** Module `debug`: Continue, Pause and the steps while a session exists. */
  /** Depends on "a session exists" only: a new import per phase would re-render (flicker). */
  const inSession = $derived(debugging());
  const DebugControls = $derived(inSession ? import("../modules/debug/DebugControls.svelte") : null);
  let buildMenu = $state(false);
  let playMenu = $state(false);
  let debugMenu = $state(false);
  /** An attached session: Stop detaches, the process keeps running. */
  const detach = $derived(app.debugAttached && !app.build.running && !app.run.running);

  // Escape closes the open menu through the overlay stack (`App.svelte`).
  $effect(() => {
    if (buildMenu) return overlays.push({ id: "menu:build", modal: false, close: () => (buildMenu = false) });
  });
  $effect(() => {
    if (playMenu) return overlays.push({ id: "menu:play", modal: false, close: () => (playMenu = false) });
  });
  $effect(() => {
    if (debugMenu) return overlays.push({ id: "menu:debug", modal: false, close: () => (debugMenu = false) });
  });

  function key(action: string) {
    const k = app.keybindings[action];
    return k ? ` (${k})` : "";
  }

  /** Tooltip of the control of `action`: its label, shortcut and why it is disabled. */
  function tip(action: string, label: string) {
    return actionTitle(action, label + key(action));
  }
</script>

<header class="toolbar">
  {#if app.project || app.plainRoot}
    <button
      class="btn ghost icon sidebar-toggle"
      class:on={app.layout.sidebarVisible}
      aria-pressed={app.layout.sidebarVisible}
      title={t("action.toggle_sidebar") + key("toggle_sidebar")}
      aria-label={t("action.toggle_sidebar")}
      onclick={toggleSidebar}
    >
      <Icon name="sidebar" />
    </button>
  {/if}
  {#if info}
    <div class="project" title={info.file}>
      <span class="name">{info.name}</span>
      {#if info.engine}<span class="engine faint">{info.engine}</span>{/if}
    </div>

    <SelectionPicker />

    <div class="group">
      <div class="split build">
        <button class="btn" disabled={!isEnabled("build")} onclick={() => build({ kind: "build" })} title={tip("build", t("toolbar.build"))}>
          <Icon name="hammer" />{t("toolbar.build")}
        </button>
        <button class="btn icon caret" aria-label={t("toolbar.more")} aria-expanded={buildMenu} onclick={() => (buildMenu = !buildMenu)}>
          <Icon name="chevron" size={14} />
        </button>
        {#if buildMenu}
          <div class="menu" role="menu">
            <button role="menuitem" disabled={!isEnabled("rebuild")} title={tip("rebuild", t("toolbar.rebuild"))} onclick={() => { buildMenu = false; build({ kind: "rebuild" }); }}>{t("toolbar.rebuild")}</button>
            <button role="menuitem" disabled={!isEnabled("clean")} title={tip("clean", t("toolbar.clean"))} onclick={() => { buildMenu = false; build({ kind: "clean" }); }}>{t("toolbar.clean")}</button>
          </div>
        {/if}
      </div>
      {#if app.launching}
        <button class="btn primary" disabled>
          <span class="spinner" aria-hidden="true"></span>{t("toolbar.launching")}
        </button>
      {:else if app.build.running || app.run.running || debugging()}
        <!-- Stop takes Play's place while something Fennec started runs. -->
        <button class="btn primary stop" disabled={!isEnabled("stop")} onclick={stop} title={tip("stop", detach ? t("toolbar.detachTitle") : t("toolbar.stop"))}>
          <Icon name="stop" />{app.build.running ? t("toolbar.stopBuild") : detach ? t("toolbar.detach") : t("toolbar.stop")}
        </button>
        {#if DebugControls}
          {#await DebugControls then m}<m.default />{/await}
        {/if}
      {:else}
        <div class="split play">
          <button class="btn primary" disabled={!isEnabled("play")} onclick={() => play(true)} title={tip("play", t("toolbar.play"))}>
            <Icon name="play" />{t("toolbar.play")}
          </button>
          <button class="btn primary icon caret" disabled={!isEnabled("run_without_build")} aria-label={t("toolbar.more")} aria-expanded={playMenu} onclick={() => (playMenu = !playMenu)}>
            <Icon name="chevron" size={14} />
          </button>
          {#if playMenu}
            <div class="menu" role="menu">
              <button role="menuitem" disabled={!isEnabled("run_without_build")} onclick={() => { playMenu = false; play(false); }}>
                {t("toolbar.runNoBuild")}<span class="faint">{app.keybindings.run_without_build ?? ""}</span>
              </button>
            </div>
          {/if}
        </div>
        {#if showDebug}
          <div class="split debug-split">
            <button class="btn debug" disabled={!isEnabled("debug")} onclick={debugPlay} title={tip("debug", t("toolbar.debugTitle"))}>
              <Icon name="bug" />{t("toolbar.debug")}
            </button>
            <button class="btn icon caret" disabled={!isEnabled("debug_attach")} title={actionTitle("debug_attach", t("toolbar.debugMore"))} aria-label={t("toolbar.debugMore")} aria-expanded={debugMenu} onclick={() => (debugMenu = !debugMenu)}>
              <Icon name="chevron" size={14} />
            </button>
            {#if debugMenu}
              <div class="menu" role="menu">
                <button role="menuitem" onclick={() => { debugMenu = false; openAttachPicker(); }}>
                  {t("action.debug_attach")}<span class="faint">{app.keybindings.debug_attach ?? ""}</span>
                </button>
              </div>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  {/if}

  <div class="spacer"></div>

  {#if UnrealMenu}
    {#await UnrealMenu then m}<m.default />{/await}
  {/if}
  <button class="btn ghost icon" title={t("toolbar.settings") + key("settings")} aria-label={t("toolbar.settings")} onclick={() => openModal({ kind: "settings" })}>
    <Icon name="gear" />
  </button>
  <button class="btn ghost icon" title={t("toolbar.close")} aria-label={t("toolbar.close")} onclick={requestCloseProject}>
    <Icon name="folder-close" />
  </button>
</header>

<svelte:window
  onclick={(e) => {
    const inside = (e.target as HTMLElement).closest(".split");
    if (buildMenu && !inside?.classList.contains("build")) buildMenu = false;
    if (playMenu && !inside?.classList.contains("play")) playMenu = false;
    if (debugMenu && !inside?.classList.contains("debug-split")) debugMenu = false;
  }}
/>

<style>
  .sidebar-toggle {
    margin-left: -6px;
  }
  .sidebar-toggle.on {
    color: var(--accent);
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 46px;
    padding: 0 10px 0 14px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-elev);
  }
  .project {
    display: flex;
    flex-direction: column;
    line-height: 1.15;
    min-width: 0;
    max-width: 220px;
  }
  .name {
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .engine {
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .group {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
  .split {
    display: flex;
    position: relative;
  }
  .split > .btn:first-child {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
  }
  .play .caret {
    border-left: 1px solid color-mix(in srgb, var(--on-accent) 35%, transparent);
  }
  .menu button {
    display: flex;
    justify-content: space-between;
    gap: 16px;
  }
  .btn.primary.stop {
    background: var(--err);
    border-color: var(--err);
    color: var(--on-strong);
  }
  .caret {
    border-left: 0;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
    width: 22px;
  }
  .menu {
    position: absolute;
    top: 32px;
    left: 0;
    z-index: 20;
    min-width: 160px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    padding: 4px;
    display: flex;
    flex-direction: column;
  }
  .menu button {
    text-align: left;
    border: 0;
    background: none;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .menu button:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .menu button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .spinner {
    width: 10px;
    height: 10px;
    border: 2px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .stop:not(:disabled) {
    color: var(--err);
  }
  @media (max-width: 900px) {
    .engine {
      display: none;
    }
  }
</style>
