<script lang="ts">
  import { onMount } from "svelte";
  import { plural, t } from "../../lib/i18n.svelte";
  import { api, type CleanTarget } from "../../lib/ipc";
  import { app, closeModal, showError, toast } from "../../lib/state.svelte";

  let targets = $state<CleanTarget[]>([]);
  let checked = $state(new Set<string>());
  let busy = $state(false);

  /** While the clean runs, Escape and the backdrop leave the dialog open (`closeModal`). */
  function setBusy(value: boolean) {
    busy = value;
    if (app.modal?.kind === "clean") app.modal.busy = value;
  }

  function close() {
    closeModal("clean");
  }

  function size(bytes: number) {
    const units = ["B", "KB", "MB", "GB", "TB"];
    let i = 0;
    let n = bytes;
    while (n >= 1024 && i < units.length - 1) {
      n /= 1024;
      i++;
    }
    return `${n.toFixed(i ? 1 : 0)} ${units[i]}`;
  }

  onMount(async () => {
    try {
      targets = await api.unreal.cleanPlan();
      checked = new Set(targets.filter((x) => x.default_checked).map((x) => x.name));
    } catch (e) {
      showError(e);
      close();
    }
  });

  const total = $derived(targets.filter((x) => checked.has(x.name)).reduce((a, x) => a + x.bytes, 0));

  function toggle(name: string) {
    const s = new Set(checked);
    if (s.has(name)) s.delete(name);
    else s.add(name);
    checked = s;
  }

  async function confirm() {
    setBusy(true);
    try {
      const freed = await api.unreal.clean([...checked]);
      toast({ severity: "info", title: t("clean.title"), message: t("clean.done", { size: size(freed) }) });
      setBusy(false);
      close();
    } catch (e) {
      showError(e);
    } finally {
      setBusy(false);
    }
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="modal" role="dialog" aria-modal="true" aria-labelledby="clean-title">
    <header id="clean-title">{t("clean.title")}</header>
    <div class="body">
      <p class="muted">{t("clean.hint")}</p>
      {#each targets as x (x.name)}
        <label class="row">
          <input type="checkbox" checked={checked.has(x.name)} onchange={() => toggle(x.name)} />
          <span class="name">{x.name}</span>
          <span class="faint">{x.paths.length > 1 ? plural("clean.folders", x.paths.length) : ""}</span>
          <span class="size mono">{size(x.bytes)}</span>
        </label>
      {/each}
    </div>
    <footer>
      <button class="btn" disabled={busy} onclick={close}>{t("clean.cancel")}</button>
      <button class="btn primary" disabled={busy || checked.size === 0 || app.editor.running} onclick={confirm}>
        {t("clean.confirm")} ({size(total)})
      </button>
    </footer>
  </div>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: auto 1fr auto auto;
    gap: 10px;
    align-items: center;
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
    cursor: pointer;
  }
  .name {
    font-weight: 600;
  }
  .size {
    min-width: 80px;
    text-align: right;
  }
</style>
