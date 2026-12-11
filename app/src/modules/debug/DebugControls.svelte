<script lang="ts">
  // Execution control of a debug session (module `debug`): beside Stop in
  // the toolbar while a session exists, loaded only then.
  import Icon from "../../components/Icon.svelte";
  import { debugControl } from "../../lib/actions.svelte";
  import { debugControls } from "../../lib/debugState";
  import { t } from "../../lib/i18n.svelte";
  import { app } from "../../lib/state.svelte";

  const enabled = $derived(debugControls(app.debugPhase));

  function title(label: string, action: string) {
    const k = app.keybindings[action];
    return k ? `${label} (${k})` : label;
  }
</script>

<div class="controls" role="group" aria-label={t("debug.controls")}>
  {#if app.debugPhase === "running"}
    <button class="btn icon" disabled={!enabled.pause} onclick={debugControl.pause} title={title(t("action.debug_pause"), "debug_pause")} aria-label={t("action.debug_pause")}>
      <Icon name="pause" />
    </button>
  {:else}
    <button
      class="btn icon go"
      disabled={!enabled.continue}
      onclick={debugControl.continue}
      title={title(t("action.debug_continue"), "debug_continue")}
      aria-label={t("action.debug_continue")}
    >
      <Icon name="continue" />
    </button>
  {/if}
  <button class="btn icon" disabled={!enabled.stepOver} onclick={debugControl.stepOver} title={title(t("action.debug_step_over"), "debug_step_over")} aria-label={t("action.debug_step_over")}>
    <Icon name="step-over" />
  </button>
  <button class="btn icon" disabled={!enabled.stepInto} onclick={debugControl.stepInto} title={title(t("action.debug_step_into"), "debug_step_into")} aria-label={t("action.debug_step_into")}>
    <Icon name="step-into" />
  </button>
  <button class="btn icon" disabled={!enabled.stepOut} onclick={debugControl.stepOut} title={title(t("action.debug_step_out"), "debug_step_out")} aria-label={t("action.debug_step_out")}>
    <Icon name="step-out" />
  </button>
</div>

<style>
  .controls {
    display: flex;
    gap: 2px;
  }
  .go:not(:disabled) {
    color: var(--ok);
  }
</style>
