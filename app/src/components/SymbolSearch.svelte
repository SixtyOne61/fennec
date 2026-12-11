<script lang="ts">
  // Go to symbol in the project (Ctrl+T). The matching state lives in Rust
  // while this is open (`index_symbols_open`) and is freed when it closes.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { api, type IndexSymbolMatch } from "../lib/ipc";
  import { highlight } from "../lib/quickOpen";
  import { app, closeModal, navigate, showError } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  let query = $state("");
  let results = $state<IndexSymbolMatch[]>([]);
  let ready = $state(false);
  let seq = 0;

  onMount(() => {
    api
      .indexSymbolsOpen()
      .then(() => (ready = true))
      .catch(showError);
    return () => void api.indexSymbolsClose().catch(() => {});
  });

  $effect(() => {
    if (!ready) return;
    const n = ++seq;
    api
      .indexSymbolsQuery(query)
      .then((r) => {
        if (n === seq) results = r;
      })
      .catch(showError);
  });

  const status = $derived(!ready ? "" : query.trim() ? t("symbols.noResults") : t("symbols.empty"));
  /** The index is still working: say the list may miss symbols. */
  const hint = $derived(app.index && app.index.state !== "ready" ? t("symbols.partial") : "");

  function pick(m: IndexSymbolMatch) {
    const s = m.symbol;
    closeModal("symbolSearch");
    navigate(s.absolute, s.line, s.column + 1);
  }
</script>

<QuickPicker
  items={results}
  key={(m) => `${m.symbol.engine}:${m.symbol.path}:${m.symbol.line}:${m.symbol.qualifiedName}`}
  bind:query
  placeholder={t("symbols.placeholder")}
  label={t("action.go_to_symbol")}
  {status}
  {hint}
  onpick={pick}
  onclose={() => closeModal("symbolSearch")}
>
  {#snippet row(m: IndexSymbolMatch)}
    <span class="kind">{t(`symbol.kind.${m.symbol.kind}`)}</span>
    <span class="name">
      {#each highlight(m.symbol.qualifiedName, m.indices, 0) as run, i (i)}<span class:hit={run.hit}>{run.text}</span>{/each}
    </span>
    <span class="where">{#if m.symbol.engine}<span class="engine">{t("symbols.engine")}</span> {/if}{m.symbol.path}:{m.symbol.line}</span>
  {/snippet}
</QuickPicker>

<style>
  .kind {
    flex: none;
    font-size: 11px;
    font-weight: 700;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: var(--radius-sm);
    padding: 1px 6px;
  }
  .name {
    flex: none;
    font-family: var(--font-mono);
  }
  .hit {
    color: var(--accent);
    font-weight: 700;
  }
  .engine {
    font-weight: 700;
    color: var(--accent);
  }
  .where {
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: var(--text-muted);
    direction: rtl;
    text-align: left;
  }
</style>
