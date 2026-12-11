<script lang="ts">
  // Files view: the project tree, virtualized like the console (only visible
  // rows are in the DOM), so an expanded Content/ with thousands of assets
  // costs the same to render as a small folder.
  import { copyText } from "../lib/clipboard";
  import { absolutePath, ensureTree, files, openFile, revealInExplorer, toggleFolder } from "../lib/files.svelte";
  import { parentOf, type TreeRow } from "../lib/fileTree";
  import { t } from "../lib/i18n.svelte";
  import { api } from "../lib/ipc";
  import { showError } from "../lib/state.svelte";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import Icon from "./Icon.svelte";

  const ROW = 22;
  const OVERSCAN = 10;

  let viewport: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let height = $state(400);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  ensureTree();

  const total = $derived(files.rows.length);
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN));
  const end = $derived(Math.min(total, Math.ceil((scrollTop + height) / ROW) + OVERSCAN));
  const visible = $derived(files.rows.slice(start, end));
  const selectedIndex = $derived(files.selected == null ? -1 : files.rows.findIndex((r) => r.path === files.selected));

  function scrollToIndex(i: number, center: boolean) {
    if (!viewport || i < 0) return;
    const top = i * ROW;
    if (center) viewport.scrollTop = Math.max(0, top - viewport.clientHeight / 2 + ROW / 2);
    else if (top < viewport.scrollTop) viewport.scrollTop = top;
    else if (top + ROW > viewport.scrollTop + viewport.clientHeight) viewport.scrollTop = top + ROW - viewport.clientHeight;
  }

  // "Reveal active file": scroll to the selected row (the tree may mount
  // before or after the reveal is done).
  $effect(() => {
    if (!files.pendingReveal || !viewport) return;
    files.pendingReveal = false;
    const i = selectedIndex;
    queueMicrotask(() => {
      scrollToIndex(i, true);
      viewport?.focus({ preventScroll: true });
    });
  });

  function activate(row: TreeRow) {
    files.selected = row.path;
    if (row.isDir) toggleFolder(row.path);
    else openFile(row);
  }

  function select(i: number) {
    const row = files.rows[Math.max(0, Math.min(total - 1, i))];
    if (!row) return;
    files.selected = row.path;
    scrollToIndex(files.rows.indexOf(row), false);
  }

  function onKey(e: KeyboardEvent) {
    const row = files.rows[selectedIndex];
    switch (e.key) {
      case "ArrowDown":
        select(selectedIndex + 1);
        break;
      case "ArrowUp":
        select(selectedIndex < 0 ? 0 : selectedIndex - 1);
        break;
      case "Home":
        select(0);
        break;
      case "End":
        select(total - 1);
        break;
      case "ArrowRight":
        if (row?.isDir && !row.expanded) toggleFolder(row.path);
        else if (row?.expanded) select(selectedIndex + 1);
        break;
      case "ArrowLeft":
        if (row?.expanded) toggleFolder(row.path);
        else if (row && parentOf(row.path)) select(files.rows.findIndex((r) => r.path === parentOf(row.path)));
        break;
      case "Enter":
        if (row) activate(row);
        break;
      default:
        return;
    }
    e.preventDefault();
  }


  function openMenu(e: MouseEvent, row: TreeRow) {
    e.preventDefault();
    files.selected = row.path;
    const abs = absolutePath(row.path);
    const at = { x: e.clientX, y: e.clientY };
    const items: MenuItem[] = [
      { label: t("files.copyPath"), run: () => copyText(abs, { anchor: at }) },
      { label: t("files.copyRelativePath"), run: () => copyText(row.path.replace(/\//g, "\\"), { anchor: at }) },
      { label: t("files.revealInExplorer"), run: () => revealInExplorer(abs) },
    ];
    if (!row.isDir) items.push({ label: t("viewer.openExternal"), run: () => api.openExternal(abs, null, null).catch(showError) });
    menu = { x: e.clientX, y: e.clientY, items };
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="viewport"
  role="tree"
  tabindex="0"
  aria-label={t("sidebar.files")}
  bind:this={viewport}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport?.scrollTop ?? 0)}
  onkeydown={onKey}
>
  <div class="sizer" style:height="{total * ROW}px">
    <div style:transform="translateY({start * ROW}px)">
      {#each visible as row (row.path)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          class="row"
          class:selected={row.path === files.selected}
          class:excluded={row.excluded}
          role="treeitem"
          aria-selected={row.path === files.selected}
          aria-expanded={row.isDir ? row.expanded : undefined}
          tabindex="-1"
          title={row.path}
          style:padding-left="{6 + row.depth * 12}px"
          onclick={() => activate(row)}
          oncontextmenu={(e) => openMenu(e, row)}
        >
          <span class="twisty" class:open={row.expanded}>
            {#if row.isDir}<Icon name="chevron" size={12} />{/if}
          </span>
          <span class="kind"><Icon name={row.isDir ? "folder" : "file"} size={14} /></span>
          <span class="name">{row.name}</span>
          {#if row.loading}<span class="faint small">…</span>{/if}
          {#if row.cloudOnly}
            <span class="cloud" title={t("files.cloudOnly")} aria-label={t("files.cloudOnly")}><Icon name="cloud" size={12} /></span>
          {/if}
        </div>
      {/each}
    </div>
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .viewport {
    flex: 1;
    min-height: 0;
    overflow: auto;
    position: relative;
  }
  .viewport:focus-visible {
    box-shadow: inset var(--focus);
  }
  .sizer {
    position: relative;
  }
  .row {
    height: 22px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding-right: 8px;
    white-space: nowrap;
    cursor: pointer;
    color: var(--text);
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.selected {
    background: var(--accent-soft);
  }
  .viewport:focus .row.selected {
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .row.excluded {
    color: var(--text-faint);
  }
  .row.excluded .kind {
    opacity: 0.6;
  }
  .twisty {
    flex: none;
    width: 12px;
    display: inline-flex;
    color: var(--text-faint);
    transform: rotate(-90deg);
    transition: transform 0.1s;
  }
  .twisty.open {
    transform: none;
  }
  .kind {
    flex: none;
    display: inline-flex;
    color: var(--text-faint);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .cloud {
    flex: none;
    display: inline-flex;
    margin-left: auto;
    color: var(--text-faint);
  }
  .small {
    font-size: 11px;
  }
</style>
