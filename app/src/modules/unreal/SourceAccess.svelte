<script lang="ts">
  // Settings > Modules > Unreal Engine: Fennec as the editor's "Source Code
  // Editor", for the engine of the open project.
  import { t } from "../../lib/i18n.svelte";
  import { api, type SourceAccessStatus } from "../../lib/ipc";
  import { app, closeModal, showError } from "../../lib/state.svelte";

  let status = $state<SourceAccessStatus | null>(null);
  let busy = $state(false);

  const unreal = $derived(app.project?.info.provider === "unreal");

  async function refresh() {
    try {
      status = await api.unreal.sourceAccess();
    } catch (e) {
      showError(e);
    }
  }

  // Also when a build ends: it may be the plugin's.
  $effect(() => {
    if (unreal && !app.build.running) void refresh();
  });

  const text = $derived.by(() => {
    if (!status) return "";
    const engine = status.engine;
    if (!status.installed) return t("unreal.access.off", { engine });
    if (!status.upToDate) return t("unreal.access.outdated", { engine });
    return t(status.preferred ? "unreal.access.on" : "unreal.access.notChosen", { engine });
  });

  async function install() {
    busy = true;
    try {
      await api.unreal.installSourceAccess();
      // Its build shows in the Build pane.
      closeModal("settings");
    } catch (e) {
      showError(e);
    } finally {
      busy = false;
    }
  }

  async function remove() {
    busy = true;
    try {
      await api.unreal.removeSourceAccess();
    } catch (e) {
      showError(e);
    } finally {
      busy = false;
      await refresh();
    }
  }
</script>

<div class="access">
  <strong>{t("unreal.access.title")}</strong>
  {#if !unreal}
    <span class="muted">{t("unreal.access.needsProject")}</span>
  {:else if status}
    <span class="muted">{text}</span>
    <div class="row">
      {#if !status.installed || !status.upToDate || !status.preferred}
        <button class="btn" disabled={busy || app.build.running} onclick={install}>
          {t(status.installed ? "unreal.access.update" : "unreal.access.install")}
        </button>
      {/if}
      {#if status.installed}
        <button class="btn ghost" disabled={busy || app.build.running} onclick={remove}>{t("unreal.access.remove")}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .access {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 8px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
</style>
