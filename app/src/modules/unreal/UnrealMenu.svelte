<script lang="ts">
  // Unreal module tools, loaded only for Unreal projects.
  import Icon from "../../components/Icon.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { actionTitle, isEnabled, liveCoding } from "../../lib/actions.svelte";
  import { api } from "../../lib/ipc";
  import { overlays } from "../../lib/overlays";
  import { app, openModal, showError } from "../../lib/state.svelte";

  let open = $state(false);

  // Escape closes it through the overlay stack (`App.svelte`).
  $effect(() => {
    if (open) return overlays.push({ id: "menu:unreal", modal: false, close: () => (open = false) });
  });

  async function run(f: () => Promise<unknown>) {
    open = false;
    try {
      await f();
    } catch (e) {
      showError(e);
    }
  }
</script>

<div class="unreal">
  {#if app.editor.running}
    <button
      class="btn"
      title={app.liveCoding ? t("unreal.liveCodingCompiling") : t("unreal.liveCoding")}
      disabled={!isEnabled("unreal_live_coding")}
      aria-busy={app.liveCoding}
      onclick={liveCoding}
    >
      {#if app.liveCoding}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="refresh" />{/if}Live Coding
    </button>
  {/if}
  <div class="wrap">
    <button class="btn ghost icon" aria-label={t("toolbar.more")} aria-expanded={open} onclick={() => (open = !open)}><Icon name="dots" /></button>
    {#if open}
      <div class="menu" role="menu">
        <button role="menuitem" disabled={!isEnabled("unreal_focus_editor")} title={actionTitle("unreal_focus_editor", t("unreal.focusEditor"))} onclick={() => run(api.unreal.focusEditor)}><Icon name="target" size={14} />{t("unreal.focusEditor")}</button>
        <button role="menuitem" disabled={!isEnabled("unreal_regenerate")} title={actionTitle("unreal_regenerate", t("unreal.regenerate"))} onclick={() => run(api.unreal.regenerate)}><Icon name="refresh" size={14} />{t("unreal.regenerate")}</button>
        <button role="menuitem" class="danger" disabled={!isEnabled("unreal_deep_clean")} title={actionTitle("unreal_deep_clean", t("unreal.deepClean"))} onclick={() => { open = false; openModal({ kind: "clean", busy: false }); }}><Icon name="broom" size={14} />{t("unreal.deepClean")}</button>
      </div>
    {/if}
  </div>
</div>

<svelte:window onclick={(e) => open && !(e.target as HTMLElement).closest(".unreal .wrap") && (open = false)} />

<style>
  .unreal {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .wrap {
    position: relative;
  }
  .spinner {
    flex: none;
    width: 10px;
    height: 10px;
    margin: 0 3px;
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
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }
  .menu {
    position: absolute;
    right: 0;
    top: 32px;
    z-index: 20;
    min-width: 240px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    padding: 4px;
    display: flex;
    flex-direction: column;
  }
  .menu button {
    display: flex;
    gap: 8px;
    align-items: center;
    text-align: left;
    border: 0;
    background: none;
    padding: 7px 10px;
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
  .danger {
    color: var(--err);
  }
</style>
