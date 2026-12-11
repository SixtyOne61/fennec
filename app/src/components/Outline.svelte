<script lang="ts">
  // Outline of the file shown in the viewer (Ctrl+Shift+O).
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { api, type OutlineRow } from "../lib/ipc";
  import { filterOutline } from "../lib/outline";
  import { app, closeModal, navigate, showError } from "../lib/state.svelte";
  import { activeTab } from "../lib/viewerTabs";
  import QuickPicker from "./QuickPicker.svelte";

  let query = $state("");
  let rows = $state<OutlineRow[]>([]);
  let loaded = $state(false);
  const file = activeTab(app.viewerTabs)?.path ?? null;

  onMount(() => {
    if (!file) return;
    api
      .indexOutline(file)
      .then((r) => (rows = r ?? []))
      .catch(showError)
      .finally(() => (loaded = true));
  });

  const items = $derived(filterOutline(rows, query));
  const status = $derived(!loaded ? "" : t("outline.empty"));
  const hint = $derived(app.index && app.index.state !== "ready" ? t("symbols.partial") : "");

  function pick(r: OutlineRow) {
    closeModal("outline");
    if (file) navigate(file, r.line, r.column + 1);
  }
</script>

<QuickPicker
  {items}
  key={(r) => `${r.line}:${r.column}:${r.label}`}
  bind:query
  placeholder={t("outline.placeholder")}
  label={t("action.file_outline")}
  {status}
  {hint}
  onpick={pick}
  onclose={() => closeModal("outline")}
>
  {#snippet row(r: OutlineRow)}
    <span class="indent" style:width="{r.depth * 14}px"></span>
    <span class="kind">{t(`symbol.kind.${r.kind}`)}</span>
    <span class="name" class:decl={!r.isDefinition}>{r.label}</span>
    <span class="line">{r.line}</span>
  {/snippet}
</QuickPicker>

<style>
  .indent {
    flex: none;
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
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
  }
  .line {
    margin-left: auto;
    flex: none;
    font-size: 12px;
    color: var(--text-muted);
  }
</style>
