<script lang="ts" module>
  export interface MenuItem {
    label: string;
    run: () => unknown;
  }
</script>

<script lang="ts">
  // Right-click menu at the pointer. Closes on a click elsewhere, Escape,
  // scroll or window blur; arrows move between items.
  import { onMount } from "svelte";
  import { overlays } from "../lib/overlays";

  let { x, y, items, onclose }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();

  let menu: HTMLDivElement | undefined = $state();
  let left = $state(0);
  let top = $state(0);

  // Keep the menu inside the window.
  $effect(() => {
    if (!menu) return;
    const r = menu.getBoundingClientRect();
    left = Math.max(4, Math.min(x, window.innerWidth - r.width - 4));
    top = Math.max(4, Math.min(y, window.innerHeight - r.height - 4));
    menu.querySelector<HTMLButtonElement>("button")?.focus();
  });

  // In the overlay stack: an action or a modal closes it. Its own Escape
  // (below) stops there and closes nothing else.
  onMount(() => overlays.push({ id: "contextMenu", modal: false, close: () => onclose() }));

  function run(item: MenuItem) {
    onclose();
    void item.run();
  }

  function onKey(e: KeyboardEvent) {
    const buttons = [...(menu?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") onclose();
    else if (e.key === "ArrowDown") buttons[(i + 1) % buttons.length]?.focus();
    else if (e.key === "ArrowUp") buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window
  onpointerdown={(e) => !menu?.contains(e.target as Node) && onclose()}
  onblur={onclose}
  onresize={onclose}
/>

<div class="ctx" role="menu" tabindex="-1" bind:this={menu} style:left="{left}px" style:top="{top}px" onkeydown={onKey}>
  {#each items as item (item.label)}
    <button role="menuitem" onclick={() => run(item)}>{item.label}</button>
  {/each}
</div>

<style>
  .ctx {
    position: fixed;
    z-index: 50;
    min-width: 180px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    padding: 4px;
    display: flex;
    flex-direction: column;
  }
  button {
    text-align: left;
    border: 0;
    background: none;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    white-space: nowrap;
  }
  button:hover,
  button:focus-visible {
    background: var(--bg-hover);
    box-shadow: none;
  }
</style>
