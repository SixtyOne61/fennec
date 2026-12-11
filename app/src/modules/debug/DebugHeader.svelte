<script lang="ts">
  // Header of the Debug panel (module `debug`): the session's state and, while
  // paused, why it stopped and where. Loaded only while the module is on.
  import Icon from "../../components/Icon.svelte";
  import { debug } from "../../lib/debug.svelte";
  import { sessionLabel, stopReason } from "../../lib/debugState";
  import { t } from "../../lib/i18n.svelte";
  import { app, revealLine } from "../../lib/state.svelte";

  const state = $derived(sessionLabel(app.debugPhase, debug.view.stop));
  const stop = $derived(app.debugPhase === "paused" ? debug.view.stop : null);
  const reason = $derived(stop ? stopReason(stop) : null);
  /** Exceptions and debug breaks stand out: something went wrong. */
  const alarm = $derived(stop?.reason === "exception");
</script>

{#if state}
  <div class="header" class:paused={!!stop} class:alarm role="status">
    <span class="phase">
      {#if app.debugPhase === "paused"}<Icon name="pause" size={14} />{:else}<span class="live" aria-hidden="true"></span>{/if}
      {t(state.key, state.params)}
    </span>
    {#if reason}
      <span class="reason" title={stop?.text ?? ""}>{t(reason.key, reason.params)}</span>
    {/if}
    {#if stop?.location}
      {@const at = stop.location}
      <button class="btn ghost loc mono" onclick={() => revealLine(at.path, at.line)} title={at.path}>
        {at.path}:{at.line}
      </button>
    {:else if stop}
      <span class="faint">{t("debug.noSource")}</span>
    {/if}
  </div>
{/if}

<style>
  .header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--bg);
    min-height: 28px;
    font-size: 12px;
    overflow: hidden;
    white-space: nowrap;
  }
  .header.paused {
    background: var(--warn-soft);
  }
  .header.alarm {
    background: color-mix(in srgb, var(--err) 14%, var(--bg));
  }
  .phase {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }
  .reason {
    font-weight: 600;
  }
  .alarm .reason {
    color: var(--err);
  }
  .loc {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 6px;
    height: 22px;
    font-size: 12px;
  }
  .live {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }
</style>
