<script lang="ts">
  import { onMount } from "svelte";
  import { closeProject, projectCloseEffects } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { closeModal } from "../lib/state.svelte";

  // Live: a build that ends while the dialog is open leaves the list.
  const effects = $derived(projectCloseEffects());
  let cancel: HTMLButtonElement;

  // Cancel has the focus: Enter does not close the project by accident.
  onMount(() => cancel.focus());
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && closeModal("closeProject")}>
  <div class="modal" role="alertdialog" aria-modal="true" aria-labelledby="close-project-title">
    <header id="close-project-title">{t("closeProject.title")}</header>
    <div class="body">
      <ul>
        {#each effects as e (e)}
          <li>{t(`closeProject.${e}`)}</li>
        {/each}
      </ul>
    </div>
    <footer>
      <button class="btn" bind:this={cancel} onclick={() => closeModal("closeProject")}>{t("closeProject.cancel")}</button>
      <button class="btn danger" onclick={() => void closeProject()}>{t("closeProject.confirm")}</button>
    </footer>
  </div>
</div>

<style>
  .modal {
    width: min(460px, calc(100vw - 32px));
  }
  ul {
    margin: 4px 0 0;
    padding-left: 18px;
    line-height: 1.6;
  }
</style>
