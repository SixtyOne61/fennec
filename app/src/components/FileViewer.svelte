<script lang="ts">
  import type { EditorView } from "@codemirror/view";
  import { t } from "../lib/i18n.svelte";
  import { api } from "../lib/ipc";
  import { app, showError } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let host: HTMLDivElement | undefined = $state();
  let view: EditorView | null = null;
  let loadedPath = "";
  let truncated = $state(false);
  let error = $state("");

  const target = $derived(app.viewer!);

  $effect(() => {
    const { path, line } = target;
    if (!host) return;
    void (async () => {
      const cm = await import("../lib/codemirror");
      if (path === loadedPath && view) {
        if (line) cm.goToLine(view, line);
        return;
      }
      try {
        const file = await api.readTextFile(path);
        error = "";
        truncated = file.truncated;
        view?.destroy();
        view = cm.createViewer(host!, path, file.content, line);
        loadedPath = path;
      } catch (e) {
        error = String(e);
      }
    })();
  });

  $effect(() => () => view?.destroy());

  function external() {
    api.openExternal(target.path, target.line, target.column).catch(showError);
  }
</script>

<section class="viewer">
  <div class="bar">
    <Icon name="file" size={14} />
    <span class="path mono" title={target.path}>{target.path}{target.line ? `:${target.line}` : ""}</span>
    <span class="tag">{t("viewer.readOnly")}</span>
    {#if truncated}<span class="sev-warning">{t("viewer.truncated")}</span>{/if}
    <span class="spacer"></span>
    <button class="btn ghost" onclick={external}><Icon name="external" size={14} />{t("viewer.openExternal")}</button>
    <button class="btn ghost icon" aria-label={t("viewer.close")} title={t("viewer.close")} onclick={() => (app.viewer = null)}><Icon name="x" size={14} /></button>
  </div>
  {#if error}<p class="sev-error err">{error}</p>{/if}
  <div class="host" bind:this={host}></div>
</section>

<style>
  .viewer {
    display: grid;
    grid-template-rows: auto auto 1fr;
    min-height: 0;
    background: var(--bg-elev);
    --cm-keyword: #a3407a;
    --cm-string: #3a7a2c;
    --cm-number: #b05a12;
    --cm-comment: var(--text-faint);
    --cm-type: #2c6fb7;
    --cm-function: #7a4fb0;
    --cm-meta: #8a6d1f;
  }
  :global(:root[data-theme="dark"]) .viewer {
    --cm-keyword: #e48ac1;
    --cm-string: #9fd38a;
    --cm-number: #f3a96b;
    --cm-type: #79b4f2;
    --cm-function: #c3a2f0;
    --cm-meta: #e0c36e;
  }
  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme="light"])) .viewer {
      --cm-keyword: #e48ac1;
      --cm-string: #9fd38a;
      --cm-number: #f3a96b;
      --cm-type: #79b4f2;
      --cm-function: #c3a2f0;
      --cm-meta: #e0c36e;
    }
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
    min-width: 0;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .tag {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-faint);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
  }
  .spacer {
    flex: 1;
  }
  .host {
    min-height: 0;
    overflow: hidden;
  }
  .err {
    margin: 8px 12px;
  }
</style>
