<script lang="ts">
  // Build configuration, platform, target and run mode behind one summary
  // button: they change rarely, so they do not each take toolbar space.
  import { tick } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { api, type RunMode } from "../lib/ipc";
  import { overlays } from "../lib/overlays";
  import { app, showError } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const info = $derived(app.project?.info);
  let popover: HTMLDivElement | undefined = $state();

  const summary = $derived.by(() => {
    const s = app.selection;
    if (!s || !info) return "";
    const parts = [s.configuration];
    if (info.platforms.length > 1) parts.push(s.platform);
    if (info.targets.length > 0 && s.target) parts.push(s.target);
    if (info.run_modes.length > 1 && app.runMode) parts.push(t(`mode.${app.runMode}`));
    if (info.run_modes.length > 0 && app.launchArgs.trim()) parts.push(app.launchArgs.trim());
    return parts.join(" · ");
  });

  async function persist() {
    if (!app.selection) return;
    try {
      await api.setSelection($state.snapshot(app.selection), app.runMode);
    } catch (e) {
      showError(e);
    }
  }

  // Saved as typed: Escape or a click outside removes the field before it
  // could fire `change`, and Play must see the latest value.
  function persistLaunchArgs() {
    api.setLaunchArgs(app.launchArgs).catch(showError);
  }

  // Opened from the button or the command palette: focus the first field.
  $effect(() => {
    if (!app.selectionOpen) return;
    void tick().then(() => popover?.querySelector<HTMLElement>("select")?.focus());
  });

  function close() {
    app.selectionOpen = false;
  }

  // Escape closes it through the overlay stack (`App.svelte`).
  $effect(() => {
    if (!app.selectionOpen) return;
    return overlays.push({ id: "selection", modal: false, close });
  });

  function onWindowClick(e: MouseEvent) {
    if (app.selectionOpen && !(e.target as HTMLElement).closest(".selection")) close();
  }
</script>

<svelte:window onclick={onWindowClick} />

{#if app.selection && info}
  <div class="selection">
    <button
      class="btn summary"
      aria-haspopup="dialog"
      aria-expanded={app.selectionOpen}
      title={t("toolbar.selection")}
      onclick={() => (app.selectionOpen = !app.selectionOpen)}
    >
      <span class="text">{summary}</span>
      <Icon name="chevron" size={14} />
    </button>
    {#if app.selectionOpen}
      <div class="popover" role="dialog" aria-label={t("toolbar.selection")} bind:this={popover}>
        <label>
          <span>{t("toolbar.configuration")}</span>
          <select bind:value={app.selection.configuration} onchange={persist}>
            {#each info.configurations as c (c)}<option value={c}>{c}</option>{/each}
          </select>
        </label>
        {#if info.platforms.length > 1}
          <label>
            <span>{t("toolbar.platform")}</span>
            <select bind:value={app.selection.platform} onchange={persist}>
              {#each info.platforms as p (p)}<option value={p}>{p}</option>{/each}
            </select>
          </label>
        {/if}
        {#if info.targets.length > 0}
          <label>
            <span>{t("toolbar.target")}</span>
            <select bind:value={app.selection.target} onchange={persist}>
              {#each info.targets as tg (tg.name)}<option value={tg.name}>{tg.name}</option>{/each}
            </select>
          </label>
        {/if}
        {#if info.run_modes.length > 1}
          <label>
            <span>{t("toolbar.mode")}</span>
            <select bind:value={app.runMode} onchange={persist}>
              {#each info.run_modes as m (m)}<option value={m as RunMode}>{t(`mode.${m}`)}</option>{/each}
            </select>
          </label>
        {/if}
        {#if info.run_modes.length > 0}
          <label>
            <span>{t("toolbar.launchArgs")}</span>
            <input
              type="text"
              spellcheck="false"
              autocomplete="off"
              placeholder={t("toolbar.launchArgsPlaceholder")}
              title={t("toolbar.launchArgsHint")}
              bind:value={app.launchArgs}
              oninput={persistLaunchArgs}
            />
          </label>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .selection {
    position: relative;
    min-width: 0;
  }
  .summary {
    max-width: 360px;
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .popover {
    position: absolute;
    top: 34px;
    left: 0;
    z-index: 30;
    display: grid;
    gap: 10px;
    min-width: 260px;
    padding: 12px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: var(--shadow);
  }
  label {
    display: grid;
    gap: 4px;
  }
  label span {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
  }
  select,
  input {
    width: 100%;
  }
</style>
