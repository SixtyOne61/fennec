<script lang="ts">
  // "Attach to process…" (module `debug`): the user's processes, those
  // running the project's code and the editors first, filtered as typed.
  // Loaded with import() only while open.
  import QuickPicker from "../../components/QuickPicker.svelte";
  import { filterProcesses } from "../../lib/debugAttach";
  import { errorMessage, t } from "../../lib/i18n.svelte";
  import { api, type DebugProcess } from "../../lib/ipc";
  import { closeModal, showError } from "../../lib/state.svelte";

  let query = $state("");
  let list = $state<DebugProcess[] | null>(null);
  let error = $state("");

  api.debug.processes().then(
    (l) => (list = l),
    (e) => (error = errorMessage(e)),
  );

  const items = $derived(list ? filterProcesses(list, query) : []);
  const status = $derived(error ? t("debug.attach.error", { error }) : list ? t("debug.attach.none") : t("debug.attach.loading"));

  function close() {
    closeModal("attach");
  }

  async function pick(p: DebugProcess) {
    close();
    try {
      await api.debug.attach(p.pid);
    } catch (e) {
      showError(e);
    }
  }
</script>

<QuickPicker
  {items}
  key={(p) => String(p.pid)}
  bind:query
  placeholder={t("debug.attach.placeholder")}
  label={t("debug.attach.title")}
  hint={t("debug.attach.hint")}
  {status}
  onpick={pick}
  onclose={close}
>
  {#snippet row(p: DebugProcess)}
    <span class="what" title={p.path ?? p.name}>
      <span class="name">{p.name}</span>
      {#if p.project}<span class="tag">{t("debug.attach.project")}</span>{:else if p.editor}<span class="tag muted">{t("debug.attach.editor")}</span>{/if}
      {#if p.title}<span class="title faint">{p.title}</span>{/if}
    </span>
    <span class="pid mono faint">{p.pid}</span>
  {/snippet}
</QuickPicker>

<style>
  .what {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name {
    white-space: nowrap;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }
  .tag {
    font-size: 11px;
    font-weight: 600;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: var(--radius-sm);
    padding: 1px 6px;
    white-space: nowrap;
  }
  .tag.muted {
    color: var(--text-muted);
    background: var(--bg-hover);
  }
  .pid {
    font-size: 12px;
    flex-shrink: 0;
  }
</style>
