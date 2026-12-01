<script lang="ts">
  import { build, canRun, canStop, closeProject, play, stop } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { api, type RunMode } from "../lib/ipc";
  import { app, showError } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const info = $derived(app.project?.info);
  const isUnreal = $derived(info?.provider === "unreal");
  const UnrealMenu = $derived(isUnreal ? import("../modules/unreal/UnrealMenu.svelte") : null);
  let buildMenu = $state(false);

  async function persist() {
    if (!app.selection) return;
    try {
      await api.setSelection($state.snapshot(app.selection), app.runMode);
    } catch (e) {
      showError(e);
    }
  }

  function key(action: string) {
    const k = app.keybindings[action];
    return k ? ` (${k})` : "";
  }
</script>

<header class="toolbar">
  {#if info}
    <div class="project" title={info.file}>
      <span class="name">{info.name}</span>
      {#if info.engine}<span class="engine faint">{info.engine}</span>{/if}
    </div>

    {#if app.selection}
      <div class="group">
        <select aria-label={t("toolbar.configuration")} title={t("toolbar.configuration")} bind:value={app.selection.configuration} onchange={persist}>
          {#each info.configurations as c (c)}<option value={c}>{c}</option>{/each}
        </select>
        {#if info.platforms.length > 1}
          <select aria-label={t("toolbar.platform")} bind:value={app.selection.platform} onchange={persist}>
            {#each info.platforms as p (p)}<option value={p}>{p}</option>{/each}
          </select>
        {/if}
        {#if info.targets.length > 0}
          <select aria-label={t("toolbar.target")} title={t("toolbar.target")} bind:value={app.selection.target} onchange={persist}>
            {#each info.targets as tg (tg.name)}<option value={tg.name}>{tg.name}</option>{/each}
          </select>
        {/if}
        {#if info.run_modes.length > 1}
          <select aria-label={t("toolbar.mode")} title={t("toolbar.mode")} bind:value={app.runMode} onchange={persist}>
            {#each info.run_modes as m (m)}<option value={m as RunMode}>{t(`mode.${m}`)}</option>{/each}
          </select>
        {/if}
      </div>
    {/if}

    <div class="group">
      <div class="split">
        <button class="btn" disabled={app.build.running} onclick={() => build({ kind: "build" })} title={t("toolbar.build") + key("build")}>
          <Icon name="hammer" />{t("toolbar.build")}
        </button>
        <button class="btn icon caret" aria-label={t("toolbar.more")} aria-expanded={buildMenu} onclick={() => (buildMenu = !buildMenu)}>
          <Icon name="chevron" size={14} />
        </button>
        {#if buildMenu}
          <div class="menu" role="menu">
            <button role="menuitem" onclick={() => { buildMenu = false; build({ kind: "rebuild" }); }}>{t("toolbar.rebuild")}</button>
            <button role="menuitem" onclick={() => { buildMenu = false; build({ kind: "clean" }); }}>{t("toolbar.clean")}</button>
          </div>
        {/if}
      </div>
      <button class="btn primary" disabled={!canRun()} onclick={() => play(true)} title={t("toolbar.play") + key("play")}>
        <Icon name="play" />{t("toolbar.play")}
      </button>
      <button class="btn icon" disabled={!canRun()} onclick={() => play(false)} title={t("toolbar.runNoBuild") + key("run_without_build")} aria-label={t("toolbar.runNoBuild")}>
        <Icon name="bolt" />
      </button>
      <button class="btn icon stop" disabled={!canStop()} onclick={stop}
        title={canStop() ? t("toolbar.stop") + key("stop") : t("toolbar.stopDisabled")} aria-label={t("toolbar.stop")}>
        <Icon name="stop" />
      </button>
    </div>
  {/if}

  <div class="spacer"></div>

  {#if UnrealMenu}
    {#await UnrealMenu then m}<m.default />{/await}
  {/if}
  <button class="btn ghost icon" title={t("toolbar.settings") + key("settings")} aria-label={t("toolbar.settings")} onclick={() => (app.settingsOpen = true)}>
    <Icon name="gear" />
  </button>
  <button class="btn ghost icon" title={t("toolbar.close")} aria-label={t("toolbar.close")} onclick={closeProject}>
    <Icon name="x" />
  </button>
</header>

<svelte:window onclick={(e) => buildMenu && !(e.target as HTMLElement).closest(".split") && (buildMenu = false)} />

<style>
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
  .menu button:hover {
    background: var(--bg-hover);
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
