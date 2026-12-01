<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { api, type Problem, type ProblemSource, type Severity } from "../lib/ipc";
  import { app, problems, showError, toast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let source = $state<ProblemSource | "all">("all");
  let hidden = $state(new Set<Severity>());
  let expanded = $state(new Set<number>());
  let list: HTMLDivElement | undefined = $state();

  const rank: Record<Severity, number> = { crash: 3, error: 2, warning: 1, info: 0 };
  const icon: Record<Severity, string> = { crash: "crash", error: "error", warning: "warning", info: "info" };

  const sorted = $derived(
    [...problems.values()]
      .filter((p) => (source === "all" || p.source === source) && !hidden.has(p.diagnostic.severity))
      .sort((a, b) => rank[b.diagnostic.severity] - rank[a.diagnostic.severity] || b.last_seen - a.last_seen),
  );

  const isUnreal = $derived(app.project?.info.provider === "unreal");
  const sources = $derived<ProblemSource[]>(isUnreal ? ["build", "editor", "run"] : ["build", "run"]);

  // Reveal a problem requested from a toast or a console line.
  $effect(() => {
    const { id, nonce } = app.reveal;
    if (!nonce) return;
    source = "all";
    hidden = new Set();
    expanded = new Set([...expanded, id]);
    queueMicrotask(() => list?.querySelector(`[data-id="${id}"]`)?.scrollIntoView({ block: "center" }));
  });

  function open(p: Problem) {
    const loc = p.diagnostic.location;
    if (loc) app.viewer = { path: loc.file, line: loc.line, column: loc.column };
    else toggle(p.id);
  }

  function toggle(id: number) {
    const s = new Set(expanded);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    expanded = s;
  }

  function toggleSeverity(s: Severity) {
    const h = new Set(hidden);
    if (h.has(s)) h.delete(s);
    else h.add(s);
    hidden = h;
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    toast({ severity: "info", title: t("problems.copied"), message: text });
  }

  async function openAsset(asset: string) {
    try {
      await api.unreal.openAsset(asset);
    } catch (e) {
      // Not reachable: fall back to copying the path (spec, Q20).
      await copy(asset);
      showError(e);
    }
  }

  function fileName(path: string) {
    return path.replace(/\\/g, "/").split("/").pop();
  }

  function clear() {
    for (const s of source === "all" ? sources : [source]) void api.clearProblems(s);
  }

  function time(ms: number) {
    return new Date(ms).toLocaleTimeString();
  }
</script>

<div class="problems">
  <div class="bar">
    <div class="seg" role="group">
      <button class="chip" aria-pressed={source === "all"} onclick={() => (source = "all")}>{t("problems.all")}</button>
      {#each sources as s (s)}
        <button class="chip" aria-pressed={source === s} onclick={() => (source = s)}>{t(`source.${s}`)}</button>
      {/each}
    </div>
    <div class="seg" role="group">
      {#each ["crash", "error", "warning"] as const as s (s)}
        <button class="chip sev-{s}" aria-pressed={!hidden.has(s)} onclick={() => toggleSeverity(s)}>
          <Icon name={icon[s]} size={13} />{t(`severity.${s}`)}
        </button>
      {/each}
    </div>
    <div class="spacer"></div>
    <button class="btn ghost" onclick={clear}>{t("problems.clear")}</button>
  </div>

  <div class="list" bind:this={list}>
    {#if sorted.length === 0}
      <p class="empty faint">{t("problems.empty")}</p>
    {/if}
    {#each sorted as p (p.id)}
      {@const d = p.diagnostic}
      <div class="item sev-bg-{d.severity}" data-id={p.id} class:open={expanded.has(p.id)}>
        <button class="head" onclick={() => open(p)} ondblclick={() => toggle(p.id)}>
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
        {#if d.details.length || d.assets.length}
          <button class="btn ghost icon more" aria-label="details" aria-expanded={expanded.has(p.id)} onclick={() => toggle(p.id)}>
            <Icon name="chevron" size={14} />
          </button>
        {/if}
        {#if expanded.has(p.id)}
          <div class="details">
            {#each d.assets as a (a)}
              <div class="asset">
                <span class="mono">{a}</span>
                {#if isUnreal}
                  <button class="btn" onclick={() => openAsset(a)}><Icon name="external" size={14} />{t("problems.openAsset")}</button>
                {/if}
                <button class="btn ghost" onclick={() => copy(a)}><Icon name="copy" size={14} />{t("problems.copyAsset")}</button>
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
  </div>
</div>

<style>
  .problems {
    position: absolute;
    inset: 0;
    display: grid;
    grid-template-rows: auto 1fr;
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
    overflow: auto;
    min-height: 0;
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
    grid-template-columns: 20px 1fr auto auto auto;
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
    white-space: normal;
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
    overflow: auto;
    max-height: 240px;
    user-select: text;
  }
</style>
