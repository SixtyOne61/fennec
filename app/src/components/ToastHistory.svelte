<script lang="ts">
  // Session history of toasts, opened from the bell in the status bar.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { overlays } from "../lib/overlays";
  import { app, clearToastHistory, markToastHistoryRead, setToastHistoryOpen } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const icon = { crash: "crash", error: "error", warning: "warning", info: "info" } as const;

  $effect(() => {
    void app.toastHistory.length;
    markToastHistoryRead();
  });

  function time(at: number | undefined) {
    return at ? new Date(at).toLocaleTimeString() : "";
  }

  // Escape closes it through the overlay stack (`App.svelte`). While it is
  // open, toasts on screen are hidden and paused, and new ones come here.
  onMount(() => {
    setToastHistoryOpen(true);
    const pop = overlays.push({ id: "toastHistory", modal: false, close: () => onclose() });
    return () => {
      pop();
      setToastHistoryOpen(false);
    };
  });
</script>

<div class="history" role="dialog" aria-label={t("toast.history")}>
  <header>
    <strong>{t("toast.history")}</strong>
    <span class="spacer"></span>
    {#if app.toastHistory.length}
      <button class="btn ghost" onclick={clearToastHistory}>{t("toast.clearHistory")}</button>
    {/if}
    <button class="btn ghost icon" aria-label={t("toast.dismiss")} onclick={onclose}><Icon name="x" size={14} /></button>
  </header>
  {#if app.toastHistory.length === 0}
    <p class="empty faint">{t("toast.historyEmpty")}</p>
  {:else}
    <ul>
      {#each app.toastHistory as x (x.id)}
        <li class="sev-{x.severity}">
          <span class="ic sev-{x.severity}"><Icon name={icon[x.severity]} size={14} /></span>
          <div class="text">
            <strong>{x.title}</strong>
            {#if x.message}<span class="msg">{x.message}</span>{/if}
          </div>
          <span class="when faint">{time(x.at)}</span>
          {#if x.action}
            <button class="btn" onclick={() => { x.action!.run(); onclose(); }}>{x.action.label}</button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .history {
    position: absolute;
    right: 0;
    bottom: calc(100% + 6px);
    width: min(440px, calc(100vw - 32px));
    max-height: 60vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: var(--shadow);
    z-index: 70;
    color: var(--text);
    font-size: 12px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 6px 12px;
    border-bottom: 1px solid var(--border);
  }
  .spacer {
    flex: 1;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    overflow: auto;
  }
  li {
    display: grid;
    grid-template-columns: auto 1fr auto auto;
    gap: 8px;
    align-items: start;
    padding: 6px 12px;
    border-left: 3px solid transparent;
  }
  li.sev-crash {
    border-left-color: var(--crash);
  }
  li.sev-error {
    border-left-color: var(--err);
  }
  li.sev-warning {
    border-left-color: var(--warn);
  }
  .ic {
    display: flex;
    padding-top: 1px;
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .msg {
    color: var(--text-muted);
    word-break: break-word;
    user-select: text;
  }
  .when {
    white-space: nowrap;
  }
  .empty {
    padding: 16px 12px;
    margin: 0;
  }
</style>
