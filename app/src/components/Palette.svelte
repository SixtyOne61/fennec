<script lang="ts">
  import { commands, type Command } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";

  let query = $state("");
  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();

  /** Subsequence match: "bld" matches "Build". */
  function score(label: string, q: string): number {
    if (!q) return 1;
    const l = label.toLowerCase();
    let pos = 0;
    let s = 0;
    for (const ch of q.toLowerCase()) {
      const i = l.indexOf(ch, pos);
      if (i < 0) return 0;
      s += i === pos ? 2 : 1;
      pos = i + 1;
    }
    return s + (l.startsWith(q.toLowerCase()) ? 5 : 0);
  }

  const items = $derived(
    commands()
      .filter((c) => c.id !== "command_palette" && (!c.enabled || c.enabled()))
      .map((c) => ({ c, s: score(c.label, query) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .map((x) => x.c),
  );

  $effect(() => {
    void query;
    index = 0;
  });

  $effect(() => input?.focus());

  function run(c: Command | undefined) {
    if (!c) return;
    app.paletteOpen = false;
    void c.run();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "ArrowDown") index = Math.min(items.length - 1, index + 1);
    else if (e.key === "ArrowUp") index = Math.max(0, index - 1);
    else if (e.key === "Enter") run(items[index]);
    else return;
    e.preventDefault();
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && (app.paletteOpen = false)}>
  <div class="modal palette" role="dialog" aria-modal="true" aria-label={t("action.command_palette")}>
    <input bind:this={input} bind:value={query} onkeydown={onKey} placeholder={t("palette.placeholder")} aria-label={t("palette.placeholder")} />
    <ul role="listbox">
      {#each items as c, i (c.id)}
        <li role="option" aria-selected={i === index}>
          <button onclick={() => run(c)} onmousemove={() => (index = i)}>
            <span>{c.label}</span>
            {#if app.keybindings[c.id]}<kbd>{app.keybindings[c.id]}</kbd>{/if}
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
  kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 1px 5px;
  }
</style>
