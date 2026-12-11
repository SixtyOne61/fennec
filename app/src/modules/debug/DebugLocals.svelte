<script lang="ts">
  // The Locals section of the Debug panel (module `debug`): the selected
  // frame's parameters, locals and `this`, shown through natvis by the
  // debug host, as a tree read on demand (a value's members when it is
  // expanded, by pages of 100). Values only go to the clipboard.
  import Icon from "../../components/Icon.svelte";
  import { copyValue, debug, expandedLocals, loadMoreLocals, locals, syncLocals, toggleLocal, valueText } from "../../lib/debug.svelte";
  import { localsRows } from "../../lib/debugLocals";
  import { t } from "../../lib/i18n.svelte";
  import { app } from "../../lib/state.svelte";

  // Reads the locals when the stop or the selected frame changes, only
  // while this section shows.
  $effect(() => {
    void debug.view.stop?.seq;
    void debug.view.stop?.selected;
    void app.debugPhase;
    void syncLocals();
  });

  const state = $derived(app.debugPhase === "paused" ? locals.state : null);
  const rows = $derived(state ? localsRows(state, expandedLocals) : []);
  const INDENT = 14;
</script>

<section class="locals" aria-label={t("debug.locals.title")}>
  <div class="section-head">
    <h3>{t("debug.locals.title")}</h3>
  </div>
  {#if !state}
    <p class="empty">{t(app.debugPhase === "running" ? "debug.locals.running" : "debug.stack.notPaused")}</p>
  {:else if state.error}
    <p class="empty">{t("debug.locals.error", { error: state.error })}</p>
  {:else if !rows.length}
    <p class="empty">{t("debug.locals.none")}</p>
  {:else}
    <ul class="tree" role="tree">
      {#each rows as row (`${row.kind}:${row.key}`)}
        {#if row.kind === "variable"}
          {@const v = row.variable}
          {@const text = valueText(v)}
          <li
            class="row"
            role="treeitem"
            aria-selected="false"
            aria-expanded={v.reference > 0 ? row.expanded : undefined}
            style:padding-left="{4 + row.depth * INDENT}px"
            title={v.unavailable === "optimizedAway" ? t("debug.locals.optimizedHint") : `${v.name}: ${v.typeName}\n${text}`}
          >
            {#if v.reference > 0}
              <button
                class="twisty"
                class:open={row.expanded}
                onclick={() => toggleLocal(row.key)}
                aria-label={t(row.expanded ? "debug.locals.collapse" : "debug.locals.expand", { name: v.name })}
              >
                <Icon name="chevron" size={12} />
              </button>
            {:else}
              <span class="twisty"></span>
            {/if}
            <span class="name mono">{v.name}</span>
            <span class="value mono" class:unavailable={v.unavailable}>{text}</span>
            <span class="type mono">{v.typeName}</span>
            <button class="copy btn ghost small" onclick={(e) => copyValue(v, e.currentTarget)} title={t("debug.locals.copy")} aria-label={t("debug.locals.copy")}>
              <Icon name="copy" size={12} />
            </button>
          </li>
        {:else if row.kind === "loading"}
          <li class="row note" style:padding-left="{22 + row.depth * INDENT}px">{t("debug.locals.loading")}</li>
        {:else}
          <li class="row" style:padding-left="{18 + row.depth * INDENT}px">
            <button class="btn small more" onclick={() => loadMoreLocals(row.key)}>
              {t("debug.locals.more", { shown: row.shown })}
            </button>
          </li>
        {/if}
      {/each}
    </ul>
  {/if}
</section>

<style>
  .locals {
    display: flex;
    flex-direction: column;
    flex: 1 1 50%;
    min-height: 0;
    border-top: 1px solid var(--border);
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
  .empty {
    margin: 0;
    padding: 8px 12px;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.5;
  }
  .tree {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: 0;
    padding: 0 0 4px;
    list-style: none;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 22px;
    padding-right: 4px;
    font-size: 12px;
    white-space: nowrap;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .twisty {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    padding: 0;
    border: none;
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  span.twisty {
    cursor: default;
  }
  /* The chevron points down when open, right when closed. */
  button.twisty:not(.open) :global(svg) {
    transform: rotate(-90deg);
  }
  .name {
    flex: none;
    color: var(--text);
  }
  .name::after {
    content: " =";
    color: var(--text-faint);
  }
  .value {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .value.unavailable {
    color: var(--text-faint);
    font-style: italic;
  }
  .type {
    flex: 0 1 auto;
    max-width: 35%;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-faint);
    font-size: 11px;
  }
  .copy {
    flex: none;
    padding: 1px 3px;
    visibility: hidden;
  }
  .row:hover .copy,
  .copy:focus-visible {
    visibility: visible;
  }
  .note {
    color: var(--text-muted);
    font-style: italic;
  }
  .more {
    margin: 2px 0;
  }
</style>
