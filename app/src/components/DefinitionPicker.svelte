<script lang="ts">
  // Go to definition found several places and cannot choose: pick one.
  import { t } from "../lib/i18n.svelte";
  import type { IndexSymbol } from "../lib/ipc";
  import { app, closeModal, showError } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  const picker = $derived(app.modal?.kind === "definitionPicker" ? app.modal : null);

  // `codeNav` is loaded when the user first navigates, not at startup.
  function openCandidate(c: IndexSymbol) {
    void import("../lib/codeNav").then((m) => m.openCandidate(c)).catch(showError);
  }
  let query = $state("");

  const items = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const all = picker?.candidates ?? [];
    if (!q) return all;
    return all.filter((c) => `${c.qualifiedName} ${c.path}`.toLowerCase().includes(q));
  });
</script>

{#if picker}
  <QuickPicker
    {items}
    key={(c) => `${c.engine}:${c.path}:${c.line}:${c.column}`}
    bind:query
    placeholder={t("codeNav.pickPlaceholder")}
    label={t("codeNav.pickLabel", { name: picker.name })}
    onpick={openCandidate}
    onclose={() => closeModal("definitionPicker")}
  >
    {#snippet row(c: IndexSymbol)}
      <span class="kind">{t(`symbol.kind.${c.kind}`)}</span>
      <span class="name">{c.qualifiedName}</span>
      {#if !c.isDefinition}<span class="decl">{t("codeNav.declaration")}</span>{/if}
      <span class="where">{#if c.engine}<span class="engine">{t("symbols.engine")}</span> {/if}{c.path}:{c.line}</span>
    {/snippet}
  </QuickPicker>
{/if}

<style>
  .engine {
    font-weight: 700;
    color: var(--accent);
  }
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
  .decl {
    flex: none;
    font-size: 11px;
    color: var(--text-muted);
  }
  .where {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: var(--text-muted);
    direction: rtl;
    text-align: left;
  }
</style>
