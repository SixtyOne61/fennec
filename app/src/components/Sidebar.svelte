<script lang="ts">
  // Left sidebar: Files (tree) and Search views. Loaded with import() the
  // first time it is shown.
  import { refreshTree } from "../lib/files.svelte";
  import { t } from "../lib/i18n.svelte";
  import { SIDEBAR_VIEWS, type SidebarView } from "../lib/layout";
  import { app } from "../lib/state.svelte";
  import FileTree from "./FileTree.svelte";
  import Icon from "./Icon.svelte";

  const icons: Record<SidebarView, string> = { files: "files", search: "search" };
</script>

<aside class="sidebar">
  <div class="views" role="tablist" aria-label={t("sidebar.views")}>
    {#each SIDEBAR_VIEWS as v (v)}
      <button role="tab" aria-selected={app.layout.sidebarView === v} onclick={() => (app.layout.sidebarView = v)}>
        <Icon name={icons[v]} size={14} />{t(`sidebar.${v}`)}
      </button>
    {/each}
    {#if app.layout.sidebarView === "files"}
      <span class="spacer"></span>
      <button class="btn ghost icon small" title={t("files.refresh")} aria-label={t("files.refresh")} onclick={refreshTree}>
        <Icon name="refresh" size={14} />
      </button>
    {/if}
  </div>
  {#if app.layout.sidebarView === "files"}
    <FileTree />
  {:else}
    <p class="soon faint">{t("sidebar.searchSoon")}</p>
  {/if}
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    height: 100%;
    background: var(--bg-elev);
  }
  .views {
    flex: none;
    display: flex;
    gap: 2px;
    padding: 4px 6px;
    border-bottom: 1px solid var(--border);
  }
  .spacer {
    flex: 1;
  }
  .views .small {
    width: 26px;
    height: 26px;
    padding: 0;
  }
  .views button[role="tab"] {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-muted);
    cursor: pointer;
  }
  .views button[role="tab"]:hover {
    background: var(--bg-hover);
    color: var(--text);
  }
  .views button[aria-selected="true"] {
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }
  .soon {
    margin: 0;
    padding: 12px;
  }
</style>
