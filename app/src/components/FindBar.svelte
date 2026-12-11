<script lang="ts">
  // The file viewer's find bar (Ctrl+F), mounted by lib/codemirror.ts as
  // CodeMirror's search panel. The ruler beside the scrollbar lives there too.
  import { closeSearchPanel, getSearchQuery, SearchQuery, setSearchQuery } from "@codemirror/search";
  import { EditorSelection } from "@codemirror/state";
  import { EditorView, runScopeHandlers } from "@codemirror/view";
  import { MAX_MATCHES, currentIndex, firstFrom, matchesOf, stepFrom } from "../lib/findMatches";
  import { t } from "../lib/i18n.svelte";
  import Icon from "./Icon.svelte";

  let { view }: { view: EditorView } = $props();

  // The view never changes for a mounted bar.
  const initial = (() => getSearchQuery(view.state))();
  let text = $state(initial.search);
  let caseSensitive = $state(initial.caseSensitive);
  let wholeWord = $state(initial.wholeWord);
  let regexp = $state(initial.regexp);
  // Bumped by refresh(): the count reads the editor state, which Svelte does not track.
  let version = $state(0);

  const info = $derived.by(() => {
    void version;
    const query = getSearchQuery(view.state);
    const matches = matchesOf(view.state);
    const sel = view.state.selection.main;
    return { valid: query.valid, total: matches.length, current: currentIndex(matches, sel.from, sel.to) };
  });

  const count = $derived.by(() => {
    if (!text) return "";
    if (!info.valid) return t("find.invalid");
    if (!info.total) return t("find.none");
    const total = info.total >= MAX_MATCHES ? `${MAX_MATCHES}+` : String(info.total);
    return info.current >= 0 ? `${info.current + 1} / ${total}` : total;
  });

  let input: HTMLInputElement | undefined = $state();

  /** Called once the bar is in the page: ready to type, the text selected. */
  export function focus() {
    input?.focus();
    input?.select();
  }

  /** Called on every editor update (a query set elsewhere, a new selection). */
  export function refresh() {
    const q = getSearchQuery(view.state);
    if (q.search !== text) text = q.search;
    caseSensitive = q.caseSensitive;
    wholeWord = q.wholeWord;
    regexp = q.regexp;
    version++;
  }

  function select(i: number) {
    const m = matchesOf(view.state)[i];
    if (!m) return;
    view.dispatch({
      selection: EditorSelection.single(m.from, m.to),
      effects: EditorView.scrollIntoView(m.from, { y: "center" }),
    });
  }

  /** Applies the query, then shows its first match from the cursor (search as you type). */
  function commit() {
    const query = new SearchQuery({ search: text, caseSensitive, wholeWord, regexp });
    if (query.eq(getSearchQuery(view.state))) return;
    view.dispatch({ effects: setSearchQuery.of(query) });
    select(firstFrom(matchesOf(view.state), view.state.selection.main.from));
  }

  function step(dir: 1 | -1) {
    const sel = view.state.selection.main;
    select(stepFrom(matchesOf(view.state), sel.from, sel.to, dir));
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      step(e.shiftKey ? -1 : 1);
    } else if (runScopeHandlers(view, e, "search-panel")) {
      e.preventDefault();
    }
  }

  function toggle(which: "case" | "word" | "regexp") {
    if (which === "case") caseSensitive = !caseSensitive;
    else if (which === "word") wholeWord = !wholeWord;
    else regexp = !regexp;
    commit();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="find" onkeydown={onKey}>
  <div class="field" class:invalid={!!text && !info.valid}>
    <Icon name="search" size={13} />
    <input
      bind:this={input}
      {...{ "main-field": "true" }}
      class="mono"
      type="text"
      spellcheck="false"
      autocomplete="off"
      placeholder={t("find.placeholder")}
      aria-label={t("find.placeholder")}
      bind:value={text}
      oninput={commit}
    />
    <button class="opt" class:on={caseSensitive} aria-pressed={caseSensitive} title={t("find.caseSensitive")}
      aria-label={t("find.caseSensitive")} onclick={() => toggle("case")}>Aa</button>
    <button class="opt word" class:on={wholeWord} aria-pressed={wholeWord} title={t("find.wholeWord")}
      aria-label={t("find.wholeWord")} onclick={() => toggle("word")}>ab</button>
    <button class="opt" class:on={regexp} aria-pressed={regexp} title={t("find.regexp")}
      aria-label={t("find.regexp")} onclick={() => toggle("regexp")}>.*</button>
  </div>
  <span class="count" class:none={!!text && (!info.valid || !info.total)} aria-live="polite">{count}</span>
  <button class="icon" title={t("find.previous")} aria-label={t("find.previous")} disabled={!info.total}
    onclick={() => step(-1)}><Icon name="up" size={14} /></button>
  <button class="icon" title={t("find.next")} aria-label={t("find.next")} disabled={!info.total}
    onclick={() => step(1)}><Icon name="chevron" size={14} /></button>
  <span class="spacer"></span>
  <button class="icon" title={t("find.close")} aria-label={t("find.close")}
    onclick={() => closeSearchPanel(view)}><Icon name="x" size={13} /></button>
</div>

<style>
  .find {
    display: flex;
    align-items: center;
    gap: 2px;
    min-width: 0;
    padding: 4px 6px 4px 8px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
    font-family: var(--font-ui);
    font-size: 12px;
    color: var(--text);
  }
  .field {
    flex: 0 1 340px;
    min-width: 120px;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 2px 0 7px;
    margin-right: 6px;
    background: var(--bg-elev);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    color: var(--text-faint);
  }
  .field:focus-within {
    border-color: var(--accent);
    box-shadow: var(--focus);
  }
  .field.invalid {
    border-color: var(--err);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--text);
    font-size: 12px;
  }
  input::placeholder {
    color: var(--text-faint);
  }
  button {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-muted);
    cursor: pointer;
    padding: 0;
  }
  button:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text);
  }
  button:focus-visible {
    outline: none;
    box-shadow: var(--focus);
  }
  button:disabled {
    color: var(--text-faint);
    opacity: 0.5;
    cursor: default;
  }
  .opt {
    width: 22px;
    height: 18px;
    font-family: var(--font-mono);
    font-size: 11px;
    line-height: 1;
  }
  .opt.word {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .opt.on {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--accent);
  }
  .icon {
    width: 24px;
    height: 24px;
  }
  .count {
    flex: none;
    min-width: 64px;
    padding-right: 4px;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .count.none {
    color: var(--err);
  }
  .spacer {
    flex: 1;
  }
</style>
