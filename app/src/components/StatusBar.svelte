<script lang="ts">
  import { enableRemoteInProject } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { app, problems } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const isUnreal = $derived(app.project?.info.provider === "unreal");

  const counts = $derived.by(() => {
    const c = { crash: 0, error: 0, warning: 0 };
    for (const p of problems.values()) {
      const s = p.diagnostic.severity;
      if (s !== "info") c[s]++;
    }
    return c;
  });

  const state = $derived(
    app.build.running ? t("status.building") : app.run.running ? t("status.running") : t("status.idle"),
  );
</script>

<footer class="status" class:busy={app.build.running} class:alarm={counts.crash > 0}>
  <span class="item">
    {#if app.build.running}<span class="spinner" aria-hidden="true"></span>{/if}
    {state}
  </span>

  {#if isUnreal}
    <span class="item" title={app.editor.external ? t("status.editorExternal") : ""}>
      <span class="dot" class:on={app.editor.running}></span>
      {app.editor.running ? (app.editor.external ? t("status.editorExternal") : t("status.editorRunning")) : t("status.noEditor")}
    </span>
    {#if app.editor.running}
      {#if app.editor.connected}
        <span class="item ok" title={t("status.editorConnected")}><Icon name="plug" size={13} />{t("status.editorConnected")}</span>
      {:else if app.editor.discoveryError}
        <span class="item faint" title={t("status.discoveryUnavailableHint", { error: app.editor.discoveryError })}>
          <Icon name="plug" size={13} />{t("status.discoveryUnavailable")}
        </span>
      {:else if app.editor.external && !app.remoteEnabledInProject}
        <button class="item link" onclick={enableRemoteInProject} title={t("status.editorNotConnected")}>
          <Icon name="plug" size={13} />{t("status.enableRemote")}
        </button>
      {/if}
    {/if}
  {/if}

  <span class="spacer"></span>

  <button class="item counts" onclick={() => (app.tab = "problems")} aria-label={t("pane.problems")}>
    {#if counts.crash}<span class="badge crash"><Icon name="crash" size={11} />{counts.crash}</span>{/if}
    <span class="sev-error"><Icon name="error" size={13} /> {counts.error}</span>
    <span class="sev-warning"><Icon name="warning" size={13} /> {counts.warning}</span>
  </button>
  <span class="item faint">v{app.version}</span>
</footer>

<style>
  .status {
    display: flex;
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
  .status.alarm {
    background: var(--crash-soft);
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
