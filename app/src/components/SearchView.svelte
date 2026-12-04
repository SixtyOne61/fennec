<script lang="ts">
  // Search view: text search in the project's files. Results are
  // virtualized (only visible rows are in the DOM): up to 10,000 matches.
  import { explanationsOn } from "../lib/explain.svelte";
  import { t } from "../lib/i18n.svelte";
  import { api } from "../lib/ipc";
  import { app, showError } from "../lib/state.svelte";
  import {
    absolute,
    allCollapsed,
    askQuestion,
    openMatch,
    resultRows,
    runSearch,
    runSemantic,
    scheduleSearch,
    search,
    semantic,
    syncProject,
    toggleAllFiles,
    toggleFile,
  } from "../lib/search.svelte";
  import { askButton, effectiveMode, location, semanticBanner, semanticBody, usedForAnswer, type SearchMode } from "../lib/semanticView";
  import { MAX_RESULTS, segments, splitPath, type ResultRow } from "../lib/searchResults";
  import Icon from "./Icon.svelte";

  const ROW = 22;
  const OVERSCAN = 10;

  let input: HTMLInputElement | undefined = $state();
  let viewport: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let height = $state(400);
  let selected = $state(-1);

  syncProject();

  /** Semantic only while semantic search is on (`ai` and its option). */
  const mode = $derived(effectiveMode(app.layout.searchMode, app.semantic));
  const banner = $derived(semanticBanner(app.semantic, app.index?.symbols ?? 0, t));
  const body = $derived(semanticBody(semantic, app.semantic, app.aiRuntime));
  const ask = $derived(askButton(app.semantic, explanationsOn()));
  let semanticList: HTMLDivElement | undefined = $state();

  function setMode(m: SearchMode) {
    if (app.layout.searchMode === m) return;
    app.layout.searchMode = m;
    input?.focus();
  }

  // The rows array is appended to in place (same reference): every derived
  // value reads `search.version` itself, or it would not see new rows.
  const total = $derived((search.version, resultRows().length));
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const end = $derived(Math.min(total, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const visible = $derived((search.version, resultRows().slice(start, end).map((row, i) => ({ row, index: start + i }))));

  // A new search starts at the top.
  $effect(() => {
    if (search.running && search.matches === 0) {
      selected = -1;
      if (viewport) viewport.scrollTop = 0;
    }
  });

  // Ctrl+Shift+F, also when it opened the view.
  $effect(() => {
    if (search.focus && input) {
      input.focus();
      input.select();
    }
  });

  function key(row: ResultRow): string {
    return row.kind === "file" ? `f:${row.path}` : `l:${row.path}:${row.match.line}`;
  }

  function activate(row: ResultRow, index: number) {
    selected = index;
    if (row.kind === "file") toggleFile(row.path);
    else openMatch(row.path, row.match.line, row.match.column);
  }

  function select(i: number) {
    if (total === 0) return;
    selected = Math.max(0, Math.min(total - 1, i));
    if (!viewport) return;
    const top = selected * ROW;
    if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = top + ROW - viewport.clientHeight;
  }

  function onListKey(e: KeyboardEvent) {
    const row = resultRows()[selected];
    switch (e.key) {
      case "ArrowDown":
        select(selected + 1);
        break;
      case "ArrowUp":
        select(selected - 1);
        break;
      case "Home":
        select(0);
        break;
      case "End":
        select(total - 1);
        break;
      case "Enter":
        if (row) activate(row, selected);
        break;
      case "ArrowLeft":
      case "ArrowRight":
        if (row?.kind === "file" && row.collapsed === (e.key === "ArrowRight")) toggleFile(row.path);
        break;
      default:
        return;
    }
    e.preventDefault();
  }

  /** Ask (Ctrl+Enter): the question, or what it is missing. */
  function onAsk() {
    if (ask === "prepare") api.semanticPrepare().catch(showError);
    else if (ask === "ask" || ask === "enable") askQuestion();
  }

  function onQueryKey(e: KeyboardEvent) {
    if (mode === "semantic") {
      if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        onAsk();
      } else if (e.key === "Enter") {
        e.preventDefault();
        void runSemantic();
      } else if (e.key === "ArrowDown") {
        const first = semanticList?.querySelector<HTMLButtonElement>("button.hit");
        if (first) {
          e.preventDefault();
          first.focus();
        }
      }
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      void runSearch();
    } else if (e.key === "ArrowDown" && total > 0) {
      e.preventDefault();
      viewport?.focus();
      select(0);
    }
  }

  /** Up / Down between semantic results. */
  function onHitKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const hits = [...(semanticList?.querySelectorAll<HTMLButtonElement>("button.hit") ?? [])];
    const i = hits.indexOf(e.currentTarget as HTMLButtonElement);
    const next = e.key === "ArrowDown" ? hits[i + 1] : i > 0 ? hits[i - 1] : input;
    if (next) {
      e.preventDefault();
      next.focus();
    }
  }

  function toggleOption(name: "matchCase" | "wholeWord" | "regex") {
    search[name] = !search[name];
    void runSearch();
  }
</script>

<div class="search">
  <div class="form">
    {#if app.semantic}
      <div class="modes" role="radiogroup" aria-label={t("search.mode")}>
        {#each [["text", t("search.modeText")], ["semantic", t("search.modeSemantic")]] as [m, label] (m)}
          <button class="mode" role="radio" aria-checked={mode === m} onclick={() => setMode(m as SearchMode)}>{label}</button>
        {/each}
      </div>
    {/if}
    <div class="field">
      <input
        type="text"
        class="query"
        class:semantic={mode === "semantic"}
        bind:this={input}
        bind:value={search.query}
        oninput={() => mode === "text" && scheduleSearch()}
        onkeydown={onQueryKey}
        placeholder={mode === "semantic" ? t("search.semanticQuery") : t("search.query")}
        aria-label={t("search.query")}
        spellcheck="false"
      />
      {#if mode === "semantic" && ask}
        <button
          class="btn small ask"
          disabled={ask === "preparing" || (ask !== "prepare" && !search.query.trim())}
          title={t(`search.askHint.${ask}`)}
          onclick={onAsk}>{t("search.ask")}</button
        >
      {/if}
      {#if mode === "text"}
      <div class="options">
        <button class="option" aria-pressed={search.matchCase} title={t("search.matchCase")} aria-label={t("search.matchCase")} onclick={() => toggleOption("matchCase")}>Aa</button>
        <button class="option word" aria-pressed={search.wholeWord} title={t("search.wholeWord")} aria-label={t("search.wholeWord")} onclick={() => toggleOption("wholeWord")}>ab</button>
        <button class="option mono" aria-pressed={search.regex} title={t("search.regex")} aria-label={t("search.regex")} onclick={() => toggleOption("regex")}>.*</button>
      </div>
      {/if}
    </div>
    {#if mode === "text"}
    <div class="row-actions">
      <button class="btn ghost small" aria-expanded={search.showGlobs} onclick={() => (search.showGlobs = !search.showGlobs)}>
        <span class="twisty" class:open={search.showGlobs}><Icon name="chevron" size={12} /></span>{t("search.globs")}
      </button>
      <span class="spacer"></span>
      {#if total > 0}
        <button class="btn ghost small" onclick={toggleAllFiles}>
          {(search.version, allCollapsed()) ? t("search.expandAll") : t("search.collapseAll")}
        </button>
      {/if}
    </div>
    {#if app.index?.engine}
      <label class="engine-option">
        <input type="checkbox" bind:checked={search.includeEngine} onchange={() => void runSearch()} />
        <span>{t("search.includeEngine")}</span>
      </label>
    {/if}
    {#if search.showGlobs}
      <label>
        <span class="faint">{t("search.include")}</span>
        <input type="text" bind:value={search.include} oninput={scheduleSearch} placeholder={t("search.globsPlaceholder")} spellcheck="false" />
      </label>
      <label>
        <span class="faint">{t("search.exclude")}</span>
        <input type="text" bind:value={search.exclude} oninput={scheduleSearch} placeholder={t("search.globsPlaceholder")} spellcheck="false" />
      </label>
    {/if}
    {/if}
  </div>

  {#if mode === "semantic"}
    {#if banner?.kind === "prepare"}
      <div class="banner">
        <p class="faint">{t("search.semanticNone")}</p>
        <button class="btn small" onclick={() => api.semanticPrepare().catch(showError)}>{t("search.semanticPrepare")}</button>
        {#if banner.estimate}<p class="faint">{t("search.semanticEstimate", { eta: banner.estimate })}</p>{/if}
        {#if banner.error}<p class="error-text">{banner.error}</p>{/if}
      </div>
    {:else if banner?.kind === "progress"}
      <div class="banner progress">
        <span class="spinner" aria-hidden="true"></span>
        <span>{banner.text}</span>
      </div>
      <p class="status faint">{t("search.semanticPartial")}</p>
    {/if}
    <div class="status" aria-live="polite">
      {#if body.kind === "loading"}
        <span class="faint"><span class="spinner" aria-hidden="true"></span>{t("search.semanticLoading")}</span>
      {:else if body.kind === "searching"}
        <span class="faint">{t("search.semanticSearching")}</span>
      {:else if body.kind === "error"}
        <div class="error">
          <strong>{t("search.semanticFailed")}</strong>
          <pre class="mono">{body.message}</pre>
        </div>
      {:else if body.kind === "hint"}
        <span class="faint">{t("search.semanticHint")}</span>
      {:else if body.kind === "noResults"}
        <span class="faint">{t("search.noResults")}</span>
      {:else if body.kind === "results"}
        <span class="faint">{t(semantic.asked ? "search.semanticCountAsked" : "search.semanticCount", { count: body.hits.length })}</span>
      {/if}
    </div>
    <div class="viewport hits" bind:this={semanticList}>
      {#if body.kind === "results"}
        {#each body.hits as hit, i (hit.file + ":" + hit.line + ":" + hit.name)}
          <button class="hit" class:used={usedForAnswer(i, semantic.asked)} title={absolute(hit.file)} onclick={() => openMatch(hit.file, hit.line, 0)} onkeydown={onHitKey}>
            <span class="hit-head">
              <span class="hit-name">{hit.name}</span>
              <span class="hit-kind">{hit.kind}</span>
            </span>
            <span class="hit-loc faint">{location(hit)}</span>
            {#if hit.excerpt.length}
              <span class="hit-excerpt mono">{hit.excerpt.join("\n")}</span>
            {/if}
          </button>
        {/each}
      {/if}
    </div>
  {:else}
  <div class="status" aria-live="polite">
    {#if search.error}
      <div class="error">
        <strong>{t("search.invalid")}</strong>
        <pre class="mono">{search.error}</pre>
      </div>
    {:else if search.running}
      <span class="faint">{t("search.searching", { matches: search.matches, files: search.files })}</span>
    {:else if search.summary}
      {#if search.summary.matches === 0}
        <span class="faint">{t("search.noResults")}</span>
      {:else}
        <span class="faint">{t("search.summary", { matches: search.summary.matches, files: search.summary.files })}</span>
      {/if}
      {#if search.summary.limitReached}
        <p class="limit">{t("search.limitReached", { max: MAX_RESULTS.toLocaleString() })}</p>
      {/if}
    {/if}
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="viewport"
    role="tree"
    tabindex="0"
    aria-label={t("sidebar.search")}
    bind:this={viewport}
    bind:clientHeight={height}
    onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
    onkeydown={onListKey}
  >
    <div class="sizer" style:height="{total * ROW}px">
      <div style:transform="translateY({start * ROW}px)">
        {#each visible as { row, index } (key(row))}
          {#if row.kind === "file"}
            {@const p = splitPath(row.path)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class="row file"
              class:selected={index === selected}
              role="treeitem"
              aria-selected={index === selected}
              aria-expanded={!row.collapsed}
              tabindex="-1"
              title={absolute(row.path)}
              onclick={() => activate(row, index)}
            >
              <span class="twisty" class:open={!row.collapsed}><Icon name="chevron" size={12} /></span>
              <span class="kind"><Icon name="file" size={14} /></span>
              <span class="name">{p.name}</span>
              <span class="dir faint">{p.dir}</span>
              <span class="count">{row.matches}</span>
            </div>
          {:else}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              class="row line"
              class:selected={index === selected}
              role="treeitem"
              aria-selected={index === selected}
              tabindex="-1"
              title="{row.path}:{row.match.line}"
              onclick={() => activate(row, index)}
            >
              <span class="num faint">{row.match.line}</span>
              <!-- One line: whitespace between tags would show (white-space: pre). -->
              <span class="text mono">{#each segments(row.match.text, row.match.ranges) as s, i (i)}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}</span>
            </div>
          {/if}
        {/each}
      </div>
    </div>
  </div>
  {/if}
</div>

<style>
  .search {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .form {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 8px 4px;
  }
  .field {
    position: relative;
    display: flex;
  }
  .query {
    flex: 1;
    padding-right: 84px;
  }
  .query.semantic {
    padding-right: 6px;
  }
  .ask {
    flex: none;
    margin-left: 4px;
  }
  .modes {
    display: flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    align-self: flex-start;
  }
  .mode {
    height: 20px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .mode:hover {
    color: var(--text);
  }
  .mode[aria-checked="true"] {
    background: var(--accent-soft);
    color: var(--text);
  }
  .banner {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin: 0 8px 6px;
    padding: 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    font-size: 12px;
  }
  .banner p {
    margin: 0;
  }
  .banner.progress {
    flex-direction: row;
    align-items: center;
  }
  .error-text {
    color: var(--err);
  }
  .hits {
    display: flex;
    flex-direction: column;
  }
  .hit {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 2px;
    padding: 6px 10px;
    border: 0;
    border-bottom: 1px solid var(--border);
    background: none;
    color: var(--text);
    text-align: left;
    font: inherit;
    cursor: pointer;
  }
  .hit:hover {
    background: var(--bg-hover);
  }
  /* Given to the model for the question. */
  .hit.used {
    box-shadow: inset 2px 0 0 var(--accent);
  }
  .hit:focus-visible {
    outline: none;
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .hit-head {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .hit-name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hit-kind {
    flex: none;
    padding: 0 5px;
    border-radius: 8px;
    background: var(--bg-active);
    color: var(--text-muted);
    font-size: 11px;
  }
  .hit-loc {
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hit-excerpt {
    font-size: 11px;
    color: var(--text-muted);
    white-space: pre;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .spinner {
    display: inline-block;
    width: 10px;
    height: 10px;
    margin-right: 6px;
    border: 2px solid var(--accent);
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
    vertical-align: -1px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .options {
    position: absolute;
    right: 3px;
    top: 3px;
    display: flex;
    gap: 1px;
  }
  .option {
    width: 26px;
    height: 22px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }
  .option:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .option[aria-pressed="true"] {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--text);
  }
  .option.word {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .row-actions {
    display: flex;
    align-items: center;
  }
  .row-actions .btn {
    height: 22px;
    padding: 0 6px;
    font-size: 12px;
    gap: 4px;
  }
  .spacer {
    flex: 1;
  }
  .engine-option {
    flex-direction: row;
    align-items: center;
    gap: 6px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .status {
    flex: none;
    padding: 0 10px 4px;
    font-size: 12px;
  }
  .status:empty {
    display: none;
  }
  .error {
    color: var(--err);
  }
  .error pre {
    margin: 4px 0 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }
  .limit {
    margin: 4px 0 0;
    padding: 4px 6px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
  }
  .viewport {
    flex: 1;
    min-height: 0;
    overflow: auto;
    position: relative;
    border-top: 1px solid var(--border);
  }
  .viewport:focus-visible {
    box-shadow: inset var(--focus);
  }
  .sizer {
    position: relative;
  }
  .row {
    height: 22px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px 0 6px;
    white-space: nowrap;
    cursor: pointer;
    color: var(--text);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.selected {
    background: var(--accent-soft);
  }
  .viewport:focus .row.selected {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .twisty {
    flex: none;
    width: 12px;
    display: inline-flex;
    color: var(--text-faint);
    transform: rotate(-90deg);
    transition: transform 0.1s;
  }
  .twisty.open {
    transform: none;
  }
  .kind {
    flex: none;
    display: inline-flex;
    color: var(--text-faint);
  }
  .name {
    flex: none;
    font-weight: 600;
  }
  .dir {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    font-size: 12px;
  }
  .count {
    flex: none;
    margin-left: auto;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--bg-active);
    color: var(--text-muted);
    font-size: 11px;
  }
  .line {
    padding-left: 24px;
  }
  .num {
    flex: none;
    min-width: 32px;
    text-align: right;
    font-size: 11px;
  }
  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    white-space: pre;
  }
  mark {
    background: var(--accent-soft);
    color: var(--text);
    border-radius: 2px;
    box-shadow: 0 0 0 1px var(--accent);
  }
</style>
