<script lang="ts">
  import { commands, type Command } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { app, closeModal } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  let query = $state("");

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

  function run(c: Command) {
    closeModal("palette");
    void c.run();
  }
</script>

<QuickPicker
  {items}
  key={(c) => c.id}
  bind:query
  placeholder={t("palette.placeholder")}
  label={t("action.command_palette")}
  onpick={run}
  onclose={() => closeModal("palette")}
>
  {#snippet row(c: Command)}
    <span>{c.label}</span>
    {#if app.keybindings[c.id]}<kbd>{app.keybindings[c.id]}</kbd>{/if}
  {/snippet}
</QuickPicker>

<style>
  kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 1px 5px;
  }
</style>
