<script lang="ts" generics="T">
  // Modal list with a search field, shared by the command palette and
  // Go to file (Ctrl+P): keyboard selection, click, backdrop to close.
  import type { Snippet } from "svelte";

  let {
    items,
    key,
    query = $bindable(""),
    placeholder,
    label,
    status = "",
    hint = "",
    onpick,
    onclose,
    row,
    disabled = () => false,
  }: {
    items: T[];
    key: (item: T) => string;
    query?: string;
    placeholder: string;
    label: string;
    /** Shown instead of the list when it is empty (e.g. "Indexing files…"). */
    status?: string;
    /** Always shown under the field (e.g. "Indexing in progress..."). */
    hint?: string;
    onpick: (item: T) => void;
    onclose: () => void;
    row: Snippet<[T]>;
    /** A row shown but not pickable (the palette's disabled commands). */
    disabled?: (item: T) => boolean;
  } = $props();

  function pick(item: T) {
    if (!disabled(item)) onpick(item);
  }

  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();

  $effect(() => {
    void items;
    index = 0;
  });

  $effect(() => input?.focus());

  $effect(() => {
    list?.children[index]?.scrollIntoView({ block: "nearest" });
  });

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown") index = Math.min(items.length - 1, index + 1);
    else if (e.key === "ArrowUp") index = Math.max(0, index - 1);
    else if (e.key === "Enter") {
      if (items[index] !== undefined) pick(items[index]);
    } else return;
    e.preventDefault();
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal palette" role="dialog" aria-modal="true" aria-label={label}>
    <input bind:this={input} bind:value={query} onkeydown={onKey} {placeholder} aria-label={placeholder} />
    {#if hint}<p class="hint muted">{hint}</p>{/if}
    {#if items.length === 0 && status}
      <p class="status muted">{status}</p>
    {/if}
    <ul role="listbox" bind:this={list}>
      {#each items as item, i (key(item))}
        <li role="option" aria-selected={i === index} aria-disabled={disabled(item) || undefined}>
          <button onclick={() => pick(item)} onmousemove={() => (index = i)}>
            {@render row(item)}
          </button>
        </li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .palette {
    padding: 8px;
  }
  input {
    width: 100%;
    height: 34px;
    font-size: 14px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }
  .status {
    margin: 10px 10px 4px;
  }
  .hint {
    margin: 6px 10px 0;
    font-size: 12px;
  }
  ul {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    overflow: auto;
    max-height: 50vh;
  }
  button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border: 0;
    background: none;
    border-radius: var(--radius-sm);
    text-align: left;
    cursor: pointer;
  }
  li[aria-selected="true"] button {
    background: var(--accent-soft);
  }
  li[aria-disabled="true"] button {
    cursor: default;
  }
  li[aria-disabled="true"][aria-selected="true"] button {
    background: var(--bg-hover);
  }
</style>
