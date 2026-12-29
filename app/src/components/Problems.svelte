<script lang="ts">
  import { problemLocation } from "../lib/agent";
  import { agentAvailable, askAgent, contextAvailable, copyContext } from "../lib/agentActions";
  import { copyText, type CopyAnchor } from "../lib/clipboard";
  import { explainAvailable, explainTarget } from "../lib/explain.svelte";
  import { problemText } from "../lib/explainEntries";
  import { t } from "../lib/i18n.svelte";
  import { api, type Problem, type ProblemSource, type Severity } from "../lib/ipc";
  import { groupByFile, matchesProblem, sortProblems, type ProblemGroup } from "../lib/problems";
  import { app, problems, restoreProblemsFilter, selectProblem, setProblemsFilter, showError } from "../lib/state.svelte";
  import { untrack } from "svelte";
  import Icon from "./Icon.svelte";

  /** The Problems tab is shown. It stays mounted while hidden (rows unfolded, scroll), its list frozen. */
  let { active = true }: { active?: boolean } = $props();

  let expanded = $state(new Set<number>());
  let list: HTMLDivElement | undefined = $state();

  const icon: Record<Severity, string> = { crash: "crash", error: "error", warning: "warning", info: "info" };

  const f = $derived(app.problemsFilter);
  const hidden = $derived(new Set(f.hidden));
  const grouped = $derived(app.layout.groupProblemsByFile);
  // While hidden, the list does no work per problem event: the map in
  // `state` is the only thing kept up to date; it is read again when shown.
  let lastAll: Problem[] = [];
  const all = $derived.by(() => {
    if (!active) return untrack(() => lastAll);
    return (lastAll = [...problems.values()]);
  });
  const sorted = $derived(sortProblems(all.filter((p) => matchesProblem(p, { source: f.source, hidden, text: f.text }))));
  const groups = $derived<ProblemGroup[]>(grouped ? groupByFile(sorted) : [{ file: null, problems: sorted }]);
  // The order of the rows on screen, for the arrow keys.
  const order = $derived(groups.flatMap((g) => g.problems));

  const explainable = $derived(explainAvailable());
  const withContext = $derived(contextAvailable());
  const withAgent = $derived(agentAvailable());
  // Buttons at the end of a row (copy context, external agent, ✨).
  const actions = $derived(Number(withContext) + Number(withAgent) + Number(explainable));

  const isUnreal = $derived(app.project?.info.provider === "unreal");
  const sources = $derived<ProblemSource[]>(isUnreal ? ["build", "editor", "run"] : ["build", "run"]);

  // Reveal a problem requested from a toast or a console line (`revealProblem`
  // already widened the filter if it hid the problem).
  $effect(() => {
    const { id, nonce } = app.reveal;
    if (!nonce) return;
    app.selectedProblem = id;
    // Untracked: reading `expanded` here would make the effect run itself again without end.
    untrack(() => setExpanded(id, true));
    queueMicrotask(() => list?.querySelector(`[data-id="${id}"]`)?.scrollIntoView({ block: "center" }));
  });

  // Keep the selected row (moved by the keys or F8) in view, once shown.
  $effect(() => {
    const id = app.selectedProblem;
    if (id == null || !active) return;
    queueMicrotask(() => list?.querySelector(`[data-id="${id}"]`)?.scrollIntoView({ block: "nearest" }));
  });

  function setExpanded(id: number, open: boolean) {
    const s = new Set(expanded);
    if (open) s.add(id);
    else s.delete(id);
    expanded = s;
  }

  function toggle(id: number) {
    setExpanded(id, !expanded.has(id));
  }

  // Clicking a row selects it and unfolds it, so a long message can be read
  // in full; clicking it again folds it back. A drag that selects text in
  // the row does neither, so the text can still be copied.
  function onRowClick(p: Problem) {
    if (window.getSelection()?.toString()) return;
    const wasSelected = app.selectedProblem === p.id;
    selectProblem(p);
    if (!wasSelected || !expanded.has(p.id)) setExpanded(p.id, true);
    else setExpanded(p.id, false);
  }

  function onKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest("input, .details")) return;
    const i = order.findIndex((p) => p.id === app.selectedProblem);
    const current = i >= 0 ? order[i] : null;
    // Ctrl+C copies the selected problem, unless some text is selected (then the browser copies it).
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c") {
      if (current && !window.getSelection()?.toString()) {
        void copyProblems([current], list?.querySelector(`[data-id="${current.id}"]`));
        e.preventDefault();
      }
      return;
    }
    switch (e.key) {
      case "ArrowDown":
      case "ArrowUp": {
        const next = order[i < 0 ? 0 : Math.min(order.length - 1, Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1)))];
        if (next) selectProblem(next);
        break;
      }
      case "ArrowRight":
        if (current) setExpanded(current.id, true);
        break;
      case "ArrowLeft":
        if (current) setExpanded(current.id, false);
        break;
      case "Enter":
        if (!current) return;
        selectProblem(current);
        // The viewer loads lazily: focus it once it is there.
        setTimeout(() => document.querySelector<HTMLElement>(".cm-content")?.focus(), 50);
        break;
      default:
        return;
    }
    e.preventDefault();
  }

  function setSource(source: ProblemSource | "all") {
    setProblemsFilter({ source });
  }

  function toggleSeverity(s: Severity) {
    const h = new Set(hidden);
    if (h.has(s)) h.delete(s);
    else h.add(s);
    setProblemsFilter({ hidden: [...h] });
  }


  // A problem as plain text: header line, location, assets, then the log details.
  function format(p: Problem) {
    const d = p.diagnostic;
    const head = `[${d.severity}] ${t(`source.${p.source}`)}${d.code ? ` ${d.code}` : ""}: ${d.message}${p.count > 1 ? ` (×${p.count})` : ""}`;
    const lines = [head];
    if (d.location) lines.push(`${d.location.file}:${d.location.line}`);
    for (const a of d.assets) lines.push(a);
    lines.push(...d.details);
    return lines.join("\n");
  }

  function copyProblems(list: Problem[], anchor?: CopyAnchor | null) {
    return copyText(list.map(format).join("\n\n"), { anchor });
  }

  async function openAsset(asset: string, anchor: CopyAnchor) {
    try {
      await api.unreal.openAsset(asset);
    } catch (e) {
      // Not reachable: fall back to copying the path (spec, Q20).
      await copyText(asset, { anchor });
      showError(e);
    }
  }

  function fileName(path: string) {
    return path.replace(/\\/g, "/").split("/").pop();
  }

  function dirName(path: string) {
    const parts = path.replace(/\\/g, "/").split("/");
    return parts.slice(0, -1).join("/");
  }

  // What Clear empties: the problems of the selected source(s), whatever the
  // severity and text filters show.
  const clearable = $derived(all.some((p) => f.source === "all" || p.source === f.source));

  function clear() {
    for (const s of f.source === "all" ? sources : [f.source]) void api.clearProblems(s);
  }

  function time(ms: number) {
    return new Date(ms).toLocaleTimeString();
  }
</script>

<div class="problems">
  <div class="bar">
    <div class="seg" role="group">
      <button class="chip" aria-pressed={f.source === "all"} onclick={() => setSource("all")}>{t("problems.all")}</button>
      {#each sources as s (s)}
        <button class="chip" aria-pressed={f.source === s} onclick={() => setSource(s)}>{t(`source.${s}`)}</button>
      {/each}
    </div>
    <div class="seg" role="group">
      {#each ["crash", "error", "warning"] as const as s (s)}
        <button class="chip sev-{s}" aria-pressed={!hidden.has(s)} onclick={() => toggleSeverity(s)}>
          <Icon name={icon[s]} size={13} />{t(`severity.${s}`)}
        </button>
      {/each}
    </div>
    <div class="search">
      <Icon name="search" size={14} />
      <input type="search" placeholder={t("problems.filter")} aria-label={t("problems.filter")} value={f.text}
        oninput={(e) => setProblemsFilter({ text: e.currentTarget.value })} />
    </div>
    <button class="chip" aria-pressed={grouped} onclick={() => (app.layout.groupProblemsByFile = !grouped)}>
      <Icon name="file" size={13} />{t("problems.groupByFile")}
    </button>
    <div class="spacer"></div>
    <button class="btn ghost" disabled={sorted.length === 0} onclick={(e) => copyProblems(order, e.currentTarget)}>
      <Icon name="copy" size={14} />{t("problems.copyAll")}
    </button>
    <button class="btn ghost" disabled={!clearable} onclick={clear}>{t("problems.clear")}</button>
  </div>

  {#if app.problemsFilterBefore}
    <div class="widened" role="status">
      <Icon name="info" size={13} />
      <span>{t("problems.filterWidened")}</span>
      <button class="btn ghost" onclick={restoreProblemsFilter}>{t("problems.restoreFilter")}</button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="list"
    bind:this={list}
    role="listbox"
    tabindex="0"
    aria-label={t("pane.problems")}
    aria-activedescendant={app.selectedProblem != null ? `problem-${app.selectedProblem}` : undefined}
    onkeydown={onKey}
  >
    {#if sorted.length === 0}
      <p class="empty faint">
        {#if all.length > 0}
          {t("problems.noMatch")}
        {:else if app.keybindings.build}
          {t("problems.emptyHint", { key: app.keybindings.build })}
        {:else}
          {t("problems.emptyHintNoKey")}
        {/if}
      </p>
    {/if}
    {#each groups as g (g.file)}
      {#if grouped}
        <div class="group mono" title={g.file ?? ""}>
          <Icon name="file" size={13} />{g.file ? fileName(g.file) : t("problems.noFile")}
          <span class="faint">{g.file ? dirName(g.file) : ""}</span>
          <span class="count">{g.problems.length}</span>
        </div>
      {/if}
      {#each g.problems as p (p.id)}
        {@const d = p.diagnostic}
        <div
          class="item sev-bg-{d.severity}"
          id="problem-{p.id}"
          data-id={p.id}
          role="option"
          aria-selected={app.selectedProblem === p.id}
          class:open={expanded.has(p.id)}
          class:selected={app.selectedProblem === p.id}
        >
          <button class="head" tabindex="-1" onclick={() => onRowClick(p)} style:padding-right="{40 + 28 * actions}px">
            <span class="sev-{d.severity} ic"><Icon name={icon[d.severity]} /></span>
            <span class="msg">
              {#if d.code}<span class="code mono">{d.code}</span>{/if}
              {d.message}
            </span>
            {#if p.count > 1}<span class="count" title={time(p.last_seen)}>×{p.count.toLocaleString()}</span>{/if}
            <span class="where faint mono">
              {#if d.location}{fileName(d.location.file)}:{d.location.line}{:else if d.category}{d.category}{/if}
            </span>
            <span class="src faint">{t(`source.${p.source}`)}</span>
          </button>
          {#if actions > 0}
            <span class="actions">
              {#if withContext}
                <button class="btn ghost icon" tabindex="-1" title={t("agent.copyContext")} aria-label={t("agent.copyContext")}
                  onclick={(e) => copyContext({ kind: "error", message: problemText(p) }, e.currentTarget)}>
                  <Icon name="copy" size={14} />
                </button>
              {/if}
              {#if withAgent}
                <button class="btn ghost icon" tabindex="-1" title={t("agent.ask")} aria-label={t("agent.ask")}
                  onclick={() => askAgent({ kind: "error", message: problemText(p) }, problemLocation(p))}>
                  <Icon name="terminal" size={14} />
                </button>
              {/if}
              {#if explainable}
                <button class="btn ghost icon explain" tabindex="-1" title={t("explain.thisError")} aria-label={t("explain.thisError")}
                  onclick={() => explainTarget({ kind: "error", message: problemText(p) })}>
                  <Icon name="sparkles" size={14} />
                </button>
              {/if}
            </span>
          {/if}
          <button class="btn ghost icon more" tabindex="-1" aria-label={t("problems.details")} aria-expanded={expanded.has(p.id)} onclick={() => toggle(p.id)}>
            <Icon name="chevron" size={14} />
          </button>
          {#if expanded.has(p.id)}
            <div class="details">
              <div class="asset">
                <button class="btn ghost" onclick={(e) => copyProblems([p], e.currentTarget)}><Icon name="copy" size={14} />{t("problems.copyLog")}</button>
              </div>
              {#each d.assets as a (a)}
                <div class="asset">
                  <span class="mono">{a}</span>
                  {#if isUnreal}
                    <button class="btn" onclick={(e) => openAsset(a, e.currentTarget)}><Icon name="external" size={14} />{t("problems.openAsset")}</button>
                  {/if}
                  <button class="btn ghost" onclick={(e) => copyText(a, { anchor: e.currentTarget })}><Icon name="copy" size={14} />{t("problems.copyAsset")}</button>
                </div>
              {/each}
              {#if d.location}
                <div class="asset">
                  <span class="mono faint">{d.location.file}:{d.location.line}</span>
                  <button class="btn ghost" onclick={() => api.openExternal(d.location!.file, d.location!.line, d.location!.column).catch(showError)}>
                    <Icon name="external" size={14} />{t("problems.openExternal")}
                  </button>
                </div>
              {/if}
              {#if d.details.length}
                <pre class="mono">{d.details.join("\n")}</pre>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    {/each}
  </div>
</div>

<style>
  .problems {
    position: absolute;
    inset: 0;
    display: grid;
    /* The list takes the last row: the "filter widened" bar comes and goes. */
    grid-template-rows: auto auto minmax(0, 1fr);
    grid-template-areas: "bar" "widened" "list";
    /* Without this the implicit column is `auto` and grows to the longest
       message, pushing the bar (and its Clear button) out of view. */
    grid-template-columns: minmax(0, 1fr);
  }
  .bar {
    grid-area: bar;
  }
  .widened {
    grid-area: widened;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 8px 3px 10px;
    font-size: 12px;
    color: var(--text-muted);
    background: var(--bg-elev);
    border-bottom: 1px solid var(--border);
  }
  .widened .btn {
    margin-left: auto;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--border);
    flex-wrap: wrap;
  }
  .seg {
    display: flex;
    gap: 2px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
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
    background: var(--bg-elev);
    border-color: var(--border-strong);
    color: var(--text);
  }
  .chip.sev-crash[aria-pressed="true"] { color: var(--crash); }
  .chip.sev-error[aria-pressed="true"] { color: var(--err); }
  .chip.sev-warning[aria-pressed="true"] { color: var(--warn); }
  .spacer {
    flex: 1;
  }
  .list {
    grid-area: list;
    overflow: auto;
    min-height: 0;
  }
  .list:focus-visible {
    outline: none;
  }
  .list:focus-visible .item.selected {
    outline: 1px solid var(--accent);
    outline-offset: -1px;
  }
  .item.selected {
    background: var(--accent-soft);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 4px;
    color: var(--text-faint);
  }
  .search input {
    height: 22px;
    width: 180px;
  }
  .group {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    font-size: 11px;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }
  .group .faint {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
  }
  .empty {
    padding: 12px;
    margin: 0;
  }
  .item {
    position: relative;
    border-bottom: 1px solid var(--border);
  }
  .item.sev-bg-crash {
    background: var(--crash-soft);
    border-left: 3px solid var(--crash);
  }
  .item.sev-bg-error {
    border-left: 3px solid var(--err);
  }
  .item.sev-bg-warning {
    border-left: 3px solid transparent;
  }
  .head {
    width: 100%;
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) auto auto auto;
    gap: 10px;
    align-items: center;
    padding: 6px 40px 6px 10px;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
    user-select: text;
  }
  .head:hover {
    background: color-mix(in srgb, var(--bg-hover) 70%, transparent);
  }
  .ic {
    display: flex;
  }
  .msg {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item.open .msg {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .item.open .where {
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .more :global(svg) {
    transform: rotate(-90deg);
    transition: transform 0.12s;
  }
  .more[aria-expanded="true"] :global(svg) {
    transform: none;
  }
  .code {
    color: var(--text-muted);
    margin-right: 6px;
  }
  .count {
    font-size: 11px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 9px;
    background: var(--bg-active);
  }
  .where {
    font-size: 11px;
    max-width: 260px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .src {
    font-size: 11px;
    width: 56px;
    text-align: right;
  }
  .more {
    position: absolute;
    right: 6px;
    top: 3px;
  }
  .actions {
    position: absolute;
    right: 34px;
    top: 3px;
    display: flex;
  }
  .explain {
    color: var(--accent);
  }
  .details {
    padding: 2px 12px 10px 40px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .asset {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  pre {
    margin: 0;
    padding: 8px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
