<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { app, problems, type Tab } from "../lib/state.svelte";
  import Console from "./Console.svelte";
  import Problems from "./Problems.svelte";

  const isUnreal = $derived(app.project?.info.provider === "unreal");
  const tabs = $derived<Tab[]>(isUnreal ? ["editor", "build", "run", "problems"] : ["build", "run", "problems"]);

  const counts = $derived.by(() => {
    let crash = 0, error = 0, warning = 0;
    for (const p of problems.values()) {
      if (p.diagnostic.severity === "crash") crash++;
      else if (p.diagnostic.severity === "error") error++;
      else if (p.diagnostic.severity === "warning") warning++;
    }
    return { crash, error, warning };
  });

  const running = (tab: Tab) => (tab === "build" && app.build.running) || (tab === "run" && app.run.running) || (tab === "editor" && app.editor.running);
</script>

<section class="panel">
  <div class="tabs" role="tablist">
    {#each tabs as tab (tab)}
      <button role="tab" class="tab" aria-selected={app.tab === tab} onclick={() => (app.tab = tab)}>
        {#if running(tab)}<span class="live" aria-hidden="true"></span>{/if}
        {t(`pane.${tab}`)}
        {#if tab === "problems"}
          {#if counts.crash}<span class="badge crash">{counts.crash}</span>{/if}
          {#if counts.error}<span class="badge error">{counts.error}</span>{/if}
          {#if counts.warning}<span class="badge warning">{counts.warning}</span>{/if}
        {/if}
      </button>
    {/each}
  </div>
  <div class="content">
    {#if app.tab === "problems"}
      <Problems />
    {:else}
      {#key app.tab}
        <Console pane={app.tab} />
      {/key}
    {/if}
  </div>
</section>

<style>
  .panel {
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
    background: var(--bg-sunken);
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
</style>
