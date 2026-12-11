<script lang="ts">
  // Execution control of a debug session (module `debug`): beside Stop in
  // the toolbar while a session exists, loaded only then.
  import Icon from "../../components/Icon.svelte";
  import { actionTitle, debugControl, isEnabled } from "../../lib/actions.svelte";
  import { t } from "../../lib/i18n.svelte";
  import { app } from "../../lib/state.svelte";

  function title(label: string, action: string) {
    const k = app.keybindings[action];
    return actionTitle(action, k ? `${label} (${k})` : label);
  }
</script>

<div class="controls" role="group" aria-label={t("debug.controls")}>
  {#if app.debugPhase === "running"}
    <button class="btn icon" disabled={!isEnabled("debug_pause")} onclick={debugControl.pause} title={title(t("action.debug_pause"), "debug_pause")} aria-label={t("action.debug_pause")}>
      <Icon name="pause" />
    </button>
  {:else}
    <button
      class="btn icon go"
      disabled={!isEnabled("debug_continue")}
      onclick={debugControl.continue}
      title={title(t("action.debug_continue"), "debug_continue")}
      aria-label={t("action.debug_continue")}
    >
      <Icon name="continue" />
    </button>
  {/if}
  <button class="btn icon" disabled={!isEnabled("debug_step_over")} onclick={debugControl.stepOver} title={title(t("action.debug_step_over"), "debug_step_over")} aria-label={t("action.debug_step_over")}>
    <Icon name="step-over" />
  </button>
  <button class="btn icon" disabled={!isEnabled("debug_step_into")} onclick={debugControl.stepInto} title={title(t("action.debug_step_into"), "debug_step_into")} aria-label={t("action.debug_step_into")}>
    <Icon name="step-into" />
  </button>
  <button class="btn icon" disabled={!isEnabled("debug_step_out")} onclick={debugControl.stepOut} title={title(t("action.debug_step_out"), "debug_step_out")} aria-label={t("action.debug_step_out")}>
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
