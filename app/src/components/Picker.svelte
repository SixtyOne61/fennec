<script lang="ts">
  import { openCandidate } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { app, closeModal } from "../lib/state.svelte";

  const picker = $derived(app.modal?.kind === "projectPicker" ? app.modal : null);

  function relative(file: string) {
    const f = file.replace(/\\/g, "/");
    const root = picker!.folder.replace(/\\/g, "/").replace(/\/$/, "");
    return f.startsWith(root) ? f.slice(root.length + 1) : f;
  }
</script>

{#if picker}
<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && closeModal("projectPicker")}>
  <div class="modal" role="dialog" aria-modal="true" aria-labelledby="picker-title">
    <header id="picker-title">{t("picker.title")}</header>
    <div class="body">
      <p class="muted">{t("picker.hint")}</p>
      <ul>
        {#each picker.candidates as c (c.file)}
          <li>
            <button class="item" onclick={() => openCandidate(c, picker.folder)}>
              <span class="kind">{c.provider === "unreal" ? "UE" : ".NET"}</span>
              <span class="mono">{relative(c.file)}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>
    <footer><button class="btn" onclick={() => closeModal("projectPicker")}>{t("picker.cancel")}</button></footer>
  </div>
</div>
{/if}

<style>
  ul {
    list-style: none;
    padding: 0;
    margin: 8px 0 0;
  }
  .item {
    width: 100%;
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 8px;
    border: 0;
    background: none;
    border-radius: var(--radius);
    cursor: pointer;
    text-align: left;
  }
  .item:hover {
    background: var(--bg-hover);
  }
  .kind {
    font-size: 11px;
    font-weight: 700;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: var(--radius-sm);
    padding: 2px 6px;
  }
</style>
