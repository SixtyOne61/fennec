<script lang="ts">
  // The debug session in the status bar (module `debug`): running, or paused
  // at `file:line` (a click shows the line). Loaded while a session exists.
  import Icon from "../../components/Icon.svelte";
  import { debug } from "../../lib/debug.svelte";
  import { sessionLabel } from "../../lib/debugState";
  import { t } from "../../lib/i18n.svelte";
  import { app, revealLine } from "../../lib/state.svelte";

  const label = $derived(sessionLabel(app.debugPhase, debug.view.stop));
  const at = $derived(app.debugPhase === "paused" ? (debug.view.stop?.location ?? null) : null);
</script>

{#if label}
  {#if at}
    {@const loc = at}
    <button class="item paused" onclick={() => revealLine(loc.path, loc.line)} title={loc.path}>
      <Icon name="pause" size={12} />{t(label.key, label.params)}
    </button>
  {:else}
    <span class="item" class:paused={app.debugPhase === "paused"}>
      <Icon name={app.debugPhase === "paused" ? "pause" : "bug"} size={12} />{t(label.key, label.params)}
    </span>
  {/if}
{/if}

<style>
  /* As the status bar's own items (its styles are scoped). */
  .item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  button.item {
    border: 0;
    background: none;
    cursor: pointer;
    padding: 0;
    font: inherit;
  }
  button.item:hover {
    text-decoration: underline;
  }
  .paused {
    color: var(--warn);
  }
</style>
