<script lang="ts">
  import { commands, rememberCommand, type Command } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { paletteItems } from "../lib/palette";
  import { app, closeModal } from "../lib/state.svelte";
  import QuickPicker from "./QuickPicker.svelte";

  let query = $state("");

  /** A command as the palette lists it: its state read once per render. */
  interface Row {
    id: string;
    label: string;
    enabled: boolean;
    /** Why it is disabled, translated. */
    why: string | null;
    recent: boolean;
    command: Command;
  }

  const rows = $derived(
    commands().map((c): Row => {
      const enabled = !c.enabled || c.enabled();
      const key = enabled ? null : c.reason?.();
      return {
        id: c.id,
        label: c.label,
        enabled,
        why: key ? t(key) : null,
        recent: app.recentCommands.includes(c.id),
        command: c,
      };
    }),
  );

  const items = $derived(paletteItems(rows, query, app.recentCommands));

  // Picking a disabled row does nothing (`QuickPicker`'s `disabled`): its reason is on the row.
  function run(r: Row) {
    closeModal("palette");
    rememberCommand(r.id);
    void r.command.run();
  }
</script>

<QuickPicker
  {items}
  key={(r) => r.id}
  bind:query
  placeholder={t("palette.placeholder")}
  label={t("action.command_palette")}
  onpick={run}
  disabled={(r) => !r.enabled}
  onclose={() => closeModal("palette")}
>
  {#snippet row(r: Row)}
    <span class="name" class:off={!r.enabled}>
      <span>{r.label}</span>
      {#if r.why}<small>{r.why}</small>{:else if r.recent && !query.trim()}<small>{t("palette.recent")}</small>{/if}
    </span>
    {#if app.keybindings[r.id]}<kbd class:off={!r.enabled}>{app.keybindings[r.id]}</kbd>{/if}
  {/snippet}
</QuickPicker>

<style>
  .name {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .name small {
    font-size: 12px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .off {
    color: var(--text-faint);
  }
  kbd {
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-muted);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 1px 5px;
  }
  kbd.off {
    color: var(--text-faint);
  }
</style>
