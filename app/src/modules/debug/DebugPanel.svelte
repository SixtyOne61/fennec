<script lang="ts">
  // The Debug side panel (module `debug`), on the right of the viewer during
  // a debug session: the call stack of the stopped thread and the selected
  // frame's locals. Loaded only while a session exists.
  import Icon from "../../components/Icon.svelte";
  import DebugLocals from "./DebugLocals.svelte";
  import { copyStack, debug, loadMoreFrames, openFrame } from "../../lib/debug.svelte";
  import { canOpenFrame, frameFileLine, hasMoreFrames, stackRows } from "../../lib/debugState";
  import { t } from "../../lib/i18n.svelte";
  import { app } from "../../lib/state.svelte";

  const stop = $derived(app.debugPhase === "paused" ? debug.view.stop : null);
  const rows = $derived(stop ? stackRows(stop.frames, app.layout.debugEngineFrames, stop.selected) : []);
  let loading = $state(false);

  async function more() {
    loading = true;
    try {
      await loadMoreFrames();
    } finally {
      loading = false;
    }
  }
</script>

<aside class="panel" aria-label={t("debug.panel.title")}>
  <header>
    <Icon name="bug" size={15} />
    <h2>{t("debug.panel.title")}</h2>
    <button class="btn ghost small close" onclick={() => (app.layout.debugPanelOpen = false)} title={t("debug.panel.close")} aria-label={t("debug.panel.close")}>
      <Icon name="x" size={14} />
    </button>
  </header>

  <section class="stack" aria-label={t("debug.stack.title")}>
    <div class="section-head">
      <h3>{t("debug.stack.title")}</h3>
      <label class="toggle" title={t("debug.stack.engineFramesHint")}>
        <input type="checkbox" bind:checked={app.layout.debugEngineFrames} />
        {t("debug.stack.engineFrames")}
      </label>
      <button class="btn ghost small" disabled={!stop?.frames.length} onclick={(e) => copyStack(e.currentTarget)} title={t("debug.stack.copyHint")}>
        <Icon name="copy" size={12} />{t("debug.stack.copy")}
      </button>
    </div>

    {#if !stop}
      <p class="empty">{t(app.debugPhase === "running" ? "debug.stack.running" : "debug.stack.notPaused")}</p>
    {:else if !stop.frames.length}
      <p class="empty">{t("debug.stack.none")}</p>
    {:else}
      <ol class="frames">
        {#each rows as row, i (row.kind === "frame" ? `f${row.index}` : `h${i}`)}
          {#if row.kind === "frame"}
            {@const f = row.frame}
            {@const where = frameFileLine(f)}
            {@const open = canOpenFrame(f)}
            <li>
              <button
                class="frame"
                class:selected={row.index === stop.selected}
                class:dim={!open}
                disabled={!open}
                aria-current={row.index === stop.selected ? "true" : undefined}
                title={[f.path ?? f.pdbPath, f.module].filter(Boolean).join("\n")}
                onclick={() => openFrame(row.index)}
              >
                <span class="fn mono">{f.function}</span>
                {#if where}<span class="where mono"> — {where}</span>{/if}
                {#if f.module}<span class="module">{f.module}</span>{/if}
              </button>
            </li>
          {:else}
            <li>
              <button class="folded" onclick={() => (app.layout.debugEngineFrames = true)} title={t("debug.stack.showFolded")}>
                {t("debug.stack.folded", { count: row.count })}
              </button>
            </li>
          {/if}
        {/each}
      </ol>
      {#if hasMoreFrames(stop)}
        <button class="btn small more" disabled={loading} onclick={more}>
          {t("debug.stack.more", { shown: stop.frames.length, total: stop.totalFrames })}
        </button>
      {/if}
    {/if}
  </section>

  <DebugLocals />
</aside>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    height: 100%;
    background: var(--bg-elev);
    border-left: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 12px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .close {
    padding: 2px 4px;
  }
  .stack {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    max-height: 45%;
    min-height: 0;
  }
  .section-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
    color: var(--text-muted);
    font-size: 12px;
  }
  h3 {
    flex: 1;
    margin: 0;
    font-size: 12px;
    font-weight: 600;
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    white-space: nowrap;
  }
  .empty {
    margin: 0;
    padding: 8px 12px;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.5;
  }
  .frames {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    margin: 0;
    padding: 0 0 4px;
    list-style: none;
  }
  .frame,
  .folded {
    display: block;
    width: 100%;
    padding: 2px 8px 2px 10px;
    border: none;
    border-left: 2px solid transparent;
    background: none;
    color: inherit;
    font: inherit;
    font-size: 12px;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .frame:hover:not(:disabled),
  .folded:hover {
    background: var(--bg-hover);
  }
  .frame:disabled {
    cursor: default;
  }
  .frame.selected {
    border-left-color: var(--accent);
    background: var(--accent-soft);
  }
  .dim {
    color: var(--text-faint);
  }
  .where {
    color: var(--text-muted);
  }
  .module {
    margin-left: 6px;
    color: var(--text-faint);
    font-size: 11px;
  }
  .folded {
    color: var(--text-muted);
    font-style: italic;
  }
  .more {
    align-self: flex-start;
    margin: 4px 12px 8px;
  }
</style>
