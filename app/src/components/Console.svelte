<script lang="ts">
  // Virtualized console: only visible rows are in the DOM, so 50k lines cost
  // the same to render as 50.
  import { untrack } from "svelte";
  import { copyText } from "../lib/clipboard";
  import { CategoryCounts, FilteredView, NewMarker, filterKey, type LineFilter } from "../lib/console";
  import { problemLocation } from "../lib/agent";
  import { agentAvailable, askAgent, contextAvailable, copyContext } from "../lib/agentActions";
  import { explainAvailable, explainTarget } from "../lib/explain.svelte";
  import { isErrorLine, lineError } from "../lib/explainEntries";
  import { t } from "../lib/i18n.svelte";
  import { api, type Line, type Pane } from "../lib/ipc";
  import { app, consoles, navigate, problems, revealProblem } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { pane }: { pane: Pane } = $props();

  const ROW = 18;
  const OVERSCAN = 20;
  const isEditor = $derived(pane === "editor");

  let text = $state("");
  // Level toggles are part of the per-project layout.
  const hiddenLevels = $derived(new Set(app.layout.hiddenLevels[pane]));
  let showCategories = $state(false);
  let viewport: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let height = $state(300);
  let follow = $state(true);

  const view = new FilteredView();
  const categoryCounts = new CategoryCounts();
  const muted = $derived(new Set(app.mutedCategories));
  const filter = $derived<LineFilter>({ text, hiddenLevels, mutedCategories: isEditor ? muted : new Set() });

  // Updated when lines arrive (consoleVersion) or the filter changes. The
  // index array is reused, never copied: `revision` tells when it changed.
  const revision = $derived.by(() => {
    void app.consoleVersion[pane];
    view.update(consoles[pane], filter, filterKey(filter));
    return view.revision;
  });

  const total = $derived.by(() => {
    void revision;
    return view.indexes.length;
  });
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const end = $derived(Math.min(total, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const rows = $derived.by(() => {
    void revision;
    const lines = consoles[pane].lines;
    const out: Line[] = [];
    for (let i = start; i < end; i++) out.push(lines[view.indexes[i]]);
    return out;
  });

  // "New" divider: where the lines that arrived while the pane was away begin.
  // Computed when the pane is seen again, not while it is shown.
  const marker = new NewMarker();
  let markerLine = $state.raw<Line | null>(null);
  const shown = $derived(app.tab === pane && app.focused);
  let wasShown = untrack(() => shown);
  $effect(() => {
    const now = shown;
    if (now === wasShown) return;
    wasShown = now;
    untrack(() => {
      const buf = consoles[pane];
      if (now) {
        view.update(buf, filter, filterKey(filter));
        marker.enter(buf, view.indexes);
      } else marker.leave(buf);
      markerLine = marker.line;
    });
  });

  const categories = $derived.by(() => {
    void app.consoleVersion[pane];
    if (!isEditor || !showCategories) return [];
    return categoryCounts.sorted(consoles[pane]);
  });

  $effect(() => {
    void total;
    if (follow && viewport) {
      queueMicrotask(() => viewport && (viewport.scrollTop = viewport.scrollHeight));
    }
  });

  function onScroll() {
    if (!viewport) return;
    scrollTop = viewport.scrollTop;
    const atBottom = viewport.scrollTop + viewport.clientHeight >= viewport.scrollHeight - ROW * 2;
    follow = atBottom;
  }

  function resume() {
    follow = true;
    if (viewport) viewport.scrollTop = viewport.scrollHeight;
  }

  function toggleLevel(l: string) {
    const s = new Set(hiddenLevels);
    if (s.has(l)) s.delete(l);
    else s.add(l);
    app.layout.hiddenLevels[pane] = [...s];
  }

  function toggleCategory(c: string) {
    const s = new Set(app.mutedCategories);
    if (s.has(c)) s.delete(c);
    else s.add(c);
    app.mutedCategories = [...s];
    void api.setMutedCategories(app.mutedCategories);
  }

  // A drag that selects text in the line ends with a click: it neither opens
  // the file nor reveals the problem, so the text can be copied (as in Problems).
  function clickLine(l: Line) {
    if (l.p == null || window.getSelection()?.toString()) return;
    const p = problems.get(l.p);
    const loc = p?.diagnostic.location;
    if (loc) navigate(loc.file, loc.line, loc.column);
    else revealProblem(l.p);
  }

  const explainable = $derived(explainAvailable());

  function explainLine(e: MouseEvent, l: Line) {
    e.stopPropagation();
    void explainTarget(lineError(l, l.p != null ? problems.get(l.p) : undefined));
  }

  const withContext = $derived(contextAvailable());
  const withAgent = $derived(agentAvailable());
  // Buttons at the end of an error line (copy context, external agent, ✨).
  const actions = $derived(Number(withContext) + Number(withAgent) + Number(explainable));
  // The "new" tab stays left of those buttons.
  const newRight = $derived(Math.max(32, 10 + 22 * actions));

  function copyLineContext(e: MouseEvent, l: Line) {
    e.stopPropagation();
    void copyContext(lineError(l, l.p != null ? problems.get(l.p) : undefined), e.currentTarget as Element);
  }

  function askAboutLine(e: MouseEvent, l: Line) {
    e.stopPropagation();
    const p = l.p != null ? problems.get(l.p) : undefined;
    void askAgent(lineError(l, p), problemLocation(p));
  }

  function clearPane() {
    consoles[pane].clear();
    marker.reset();
    markerLine = null;
    app.consoleVersion[pane] = consoles[pane].version;
  }

  // The lines the filters show, not the whole buffer: the button says so.
  function copyVisible(e: MouseEvent) {
    const lines = view.indexes.map((i) => consoles[pane].lines[i].t).join("\n");
    void copyText(lines, { anchor: e.currentTarget as Element });
  }

  const copyLabel = $derived(t("console.copyVisible", { count: total.toLocaleString() }));

  const LEVELS = [
    ["v", "Verbose"],
    ["l", "Log"],
    ["d", "Display"],
    ["w", "Warning"],
    ["e", "Error"],
  ] as const;
</script>

<div class="console">
  <div class="bar">
    <div class="search">
      <Icon name="search" size={14} />
      <input type="search" placeholder={t("console.filter")} bind:value={text} aria-label={t("console.filter")} />
    </div>
    <div class="levels" role="group" aria-label={t("console.levels")}>
      {#each LEVELS as [l, label] (l)}
        <button class="chip lvl-{l}" aria-pressed={!hiddenLevels.has(l)} onclick={() => toggleLevel(l)}>{label}</button>
      {/each}
    </div>
    {#if isEditor}
      <button class="chip" aria-pressed={showCategories} onclick={() => (showCategories = !showCategories)}>
        {t("console.categories")}{#if app.mutedCategories.length}&nbsp;· {t("console.mutedCount", { count: app.mutedCategories.length })}{/if}
      </button>
    {/if}
    <div class="spacer"></div>
    <span class="faint count">{total.toLocaleString()}</span>
    <button class="btn ghost" onclick={clearPane} disabled={consoles[pane].lines.length === 0 && total === 0} title={t("console.clearHint")}>{t("console.clear")}</button>
    <button class="btn ghost icon" title={copyLabel} aria-label={copyLabel} disabled={total === 0} onclick={copyVisible}><Icon name="copy" size={14} /></button>
  </div>

  {#if showCategories && isEditor}
    <div class="cats">
      {#each categories as [c, n] (c)}
        <button class="chip" aria-pressed={!muted.has(c)} onclick={() => toggleCategory(c)} title={`${n}`}>{c}</button>
      {/each}
    </div>
  {/if}

  <div class="viewport mono" bind:this={viewport} bind:clientHeight={height} onscroll={onScroll}>
    {#if total === 0}
      <p class="empty faint">
        {isEditor && !app.editor.running ? t("console.editorIdle", { key: app.keybindings.play ?? "F5" }) : t("console.empty")}
      </p>
    {/if}
    <div style:height="{total * ROW}px" class="sizer">
      <div style:transform="translateY({start * ROW}px)">
        <!-- Keyed by the line object: rows survive old lines being dropped. -->
        {#each rows as l (l)}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <div class="row lvl-{l.l}" class:link={l.p != null} class:fresh={l === markerLine} onclick={() => clickLine(l)}>{#if l === markerLine}<span class="new" style:right="{newRight}px" title={t("console.newLines")}>{t("console.new")}</span>{/if}{l.t}{#if actions > 0 && isErrorLine(l)}<span class="acts">{#if withContext}<button
                class="act" title={t("agent.copyContext")} aria-label={t("agent.copyContext")} onclick={(e) => copyLineContext(e, l)}
              ><Icon name="copy" size={12} /></button>{/if}{#if withAgent}<button
                class="act" title={t("agent.ask")} aria-label={t("agent.ask")} onclick={(e) => askAboutLine(e, l)}
              ><Icon name="terminal" size={12} /></button>{/if}{#if explainable}<button
                class="act explain" title={t("explain.thisError")} aria-label={t("explain.thisError")} onclick={(e) => explainLine(e, l)}
              ><Icon name="sparkles" size={12} /></button>{/if}</span>{/if}</div>
        {/each}
      </div>
    </div>
  </div>

  {#if !follow && total > 0}
    <button class="resume" onclick={resume}><Icon name="down" size={14} />{t("console.paused")}</button>
  {/if}
</div>

<style>
  .console {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--text-faint);
  }
  .search input {
    height: 24px;
    width: 180px;
  }
  .levels {
    display: flex;
    gap: 2px;
  }
  .chip {
    height: 22px;
    padding: 0 8px;
    font-size: 11px;
    border: 1px solid var(--border);
    background: transparent;
    border-radius: 11px;
    cursor: pointer;
    color: var(--text-faint);
  }
  .chip[aria-pressed="true"] {
    color: var(--text);
    background: var(--bg-elev);
    border-color: var(--border-strong);
  }
  .chip.lvl-w[aria-pressed="true"] {
    color: var(--warn);
  }
  .chip.lvl-e[aria-pressed="true"] {
    color: var(--err);
  }
  .spacer {
    flex: 1;
  }
  .count {
    font-size: 11px;
  }
  .cats {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 6px 8px;
    max-height: 96px;
    overflow: auto;
    border-bottom: 1px solid var(--border);
  }
  .viewport {
    flex: 1;
    overflow: auto;
    min-height: 0;
    user-select: text;
    position: relative;
  }
  .sizer {
    position: relative;
  }
  .row {
    height: 18px;
    line-height: 18px;
    padding: 0 10px;
    white-space: pre;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row.lvl-v {
    color: var(--text-faint);
  }
  .row.lvl-d {
    color: var(--text-muted);
  }
  /* Severity on the text and a left border; only crashes get a background,
     so a log full of warnings does not turn into a wall of colored bands. */
  .row {
    border-left: 3px solid transparent;
  }
  .row.lvl-w {
    color: var(--warn);
    border-left-color: color-mix(in srgb, var(--warn) 45%, transparent);
  }
  .row.lvl-e {
    color: var(--err);
    border-left-color: var(--err);
  }
  .row.lvl-f {
    color: var(--crash);
    background: var(--crash-soft);
    font-weight: 600;
    border-left-color: var(--crash);
  }
  /* Command echo: neutral, not the accent (it is not an action). */
  .row.lvl-c {
    color: var(--text-muted);
    font-style: italic;
  }
  .row.lvl-i {
    color: var(--info);
  }
  .row.link {
    cursor: pointer;
  }
  .row {
    position: relative;
  }
  /* Over the end of the line, which is cut there anyway. */
  .acts {
    position: absolute;
    right: 4px;
    top: 1px;
    display: inline-flex;
    gap: 2px;
  }
  .act {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 16px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-elev);
    color: var(--text-muted);
    cursor: pointer;
  }
  .act.explain {
    color: var(--accent);
  }
  .act:hover {
    background: var(--bg-hover);
  }
  /* Divider above the first line that arrived while away: a rule on the row's
     top edge and a small tab, inside the row so the row height stays fixed. */
  .row.fresh {
    box-shadow: inset 0 1px 0 var(--accent);
  }
  .new {
    position: absolute;
    right: 32px;
    top: 1px;
    padding: 0 6px;
    line-height: 12px;
    font-family: var(--font-ui);
    font-size: 10px;
    font-weight: 600;
    font-style: normal;
    border-radius: 0 0 var(--radius-sm) var(--radius-sm);
    background: var(--accent);
    color: var(--on-accent);
    pointer-events: none;
  }
  .row.link:hover {
    text-decoration: underline;
  }
  .empty {
    position: absolute;
    padding: 12px;
    margin: 0;
    font-family: var(--font-ui);
  }
  .resume {
    position: absolute;
    right: 16px;
    bottom: 12px;
    display: inline-flex;
    gap: 6px;
    align-items: center;
    border: 1px solid var(--border-strong);
    background: var(--bg-elev);
    border-radius: 14px;
    padding: 4px 10px;
    box-shadow: var(--shadow);
    cursor: pointer;
    font-size: 12px;
  }
</style>
