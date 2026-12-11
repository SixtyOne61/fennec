<script lang="ts">
  // Go to file (Ctrl+P). The matching state lives in Rust while this is
  // open (`fuzzy_open`) and is freed when it closes (`fuzzy_close`).
  import { onMount } from "svelte";
  import { isBinaryName, toAbsolute } from "../lib/fileTree";
  import { t } from "../lib/i18n.svelte";
  import { api, type FuzzyResult } from "../lib/ipc";
  import { highlight, parseQuickOpenQuery, splitPath } from "../lib/quickOpen";
  import { app, closeModal, navigate, projectRoot, showError, toast } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  let query = $state("");
  let results = $state<FuzzyResult[]>([]);
  let ready = $state(false);
  /** Set when the file list takes a while (first use walks the project). */
  let indexing = $state(false);
  let seq = 0;

  const parsed = $derived(parseQuickOpenQuery(query));

  onMount(() => {
    const slow = setTimeout(() => (indexing = true), 150);
    api
      .fuzzyOpen()
      .then(() => (ready = true))
      .catch(showError)
      .finally(() => {
        clearTimeout(slow);
        indexing = false;
      });
    return () => {
      clearTimeout(slow);
      void api.fuzzyClose().catch(() => {});
    };
  });

  $effect(() => {
    if (!ready) return;
    const n = ++seq;
    api
      .fuzzyQuery(parsed.path)
      .then((r) => {
        if (n === seq) results = r;
      })
      .catch(showError);
  });

  const status = $derived(
    indexing ? t("quickOpen.indexing") : !ready ? "" : parsed.path ? t("quickOpen.noResults") : t("quickOpen.noRecent"),
  );

  function close() {
    closeModal("quickOpen");
  }

  function pick(r: FuzzyResult) {
    const { line, column } = parsed;
    close();
    const path = toAbsolute(projectRoot() ?? "", r.path);
    const { name } = splitPath(r.path);
    if (isBinaryName(name)) {
      toast({
        severity: "info",
        title: t("files.binary"),
        message: name,
        action: { label: t("files.revealInExplorer"), run: () => void api.revealInExplorer(path).catch(showError) },
      });
      return;
    }
    navigate(path, line, column);
  }
</script>

<QuickPicker
  items={results}
  key={(r) => r.path}
  bind:query
  placeholder={t("quickOpen.placeholder")}
  label={t("action.quick_open")}
  {status}
  onpick={pick}
  onclose={close}
>
  {#snippet row(r: FuzzyResult)}
    {@const p = splitPath(r.path)}
    <span class="path">
      <span class="name">
        {#each highlight(p.name, r.indices, p.nameStart) as run, i (i)}<span class:hit={run.hit}>{run.text}</span>{/each}
      </span>
      {#if p.dir}
        <span class="dir">
          {#each highlight(p.dir, r.indices, 0) as run, i (i)}<span class:hit={run.hit}>{run.text}</span>{/each}
        </span>
      {/if}
    </span>
    {#if r.recent}<span class="recent">{t("quickOpen.recent")}</span>{/if}
  {/snippet}
</QuickPicker>

<style>
  .path {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
  .name {
    flex: none;
  }
  .dir {
    font-size: 12px;
    color: var(--text-muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hit {
    color: var(--accent);
    font-weight: 700;
  }
  .recent {
    flex: none;
    font-size: 11px;
    color: var(--text-muted);
  }
</style>
