<script lang="ts">
  // Places of the project to pick from: who includes this file, the header
  // or source of the active file when there are several.
  import { t } from "../lib/i18n.svelte";
  import { splitPath } from "../lib/quickOpen";
  import { app, closeModal, showError, type LocationItem } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  const picker = $derived(app.modal?.kind === "locationPicker" ? app.modal : null);

  // `codeNav` is loaded when the user first navigates, not at startup.
  function openLocation(item: LocationItem) {
    void import("../lib/codeNav").then((m) => m.openLocation(item)).catch(showError);
  }
  let query = $state("");

  const items = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const all = picker?.items ?? [];
    if (!q) return all;
    return all.filter((i) => `${i.path} ${i.detail}`.toLowerCase().includes(q));
  });
</script>

{#if picker}
  <QuickPicker
    {items}
    key={(i) => `${i.path}:${i.line ?? 0}`}
    bind:query
    placeholder={t("codeNav.locationPlaceholder")}
    label={picker.label}
    onpick={openLocation}
    onclose={() => closeModal("locationPicker")}
  >
    {#snippet row(i: LocationItem)}
      {@const p = splitPath(i.path)}
      <span class="name">{p.name}{i.line ? `:${i.line}` : ""}</span>
      {#if i.detail}<span class="detail">{i.detail}</span>{/if}
      {#if p.dir}<span class="dir">{p.dir}</span>{/if}
    {/snippet}
  </QuickPicker>
{/if}

<style>
  .name {
    flex: none;
  }
  .detail {
    flex: none;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-muted);
  }
  .dir {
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
