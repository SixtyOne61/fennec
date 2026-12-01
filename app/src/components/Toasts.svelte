<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { app, dismissToast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const icon = { crash: "crash", error: "error", warning: "warning", info: "info" } as const;
</script>

<div class="toasts" aria-live="polite">
  {#each app.toasts as x (x.id)}
    <div class="toast sev-{x.severity}" role={x.severity === "crash" || x.severity === "error" ? "alert" : "status"}>
      <span class="ic sev-{x.severity}"><Icon name={icon[x.severity]} size={18} /></span>
      <div class="text">
        <strong>{x.title}</strong>
        {#if x.message}<span class="msg">{x.message}</span>{/if}
      </div>
      <div class="actions">
        {#if x.action}
          <button class="btn" onclick={() => { x.action!.run(); dismissToast(x.id); }}>{x.action.label}</button>
        {/if}
        <button class="btn ghost icon" aria-label={t("toast.dismiss")} onclick={() => dismissToast(x.id)}><Icon name="x" size={14} /></button>
      </div>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 40px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 60;
    width: min(420px, calc(100vw - 32px));
  }
  .toast {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 10px;
    align-items: start;
    padding: 10px 10px 10px 12px;
    background: var(--bg-elev);
    border: 1px solid var(--border);
    border-left: 4px solid var(--info);
    border-radius: 8px;
    box-shadow: var(--shadow);
    animation: in 0.18s ease-out;
  }
  .toast.sev-error {
    border-left-color: var(--err);
  }
  .toast.sev-warning {
    border-left-color: var(--warn);
  }
  .toast.sev-crash {
    border-left-color: var(--crash);
    background: var(--crash-soft);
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
    font-size: 12px;
    overflow: hidden;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    word-break: break-word;
    user-select: text;
  }
  .actions {
    display: flex;
    gap: 4px;
  }
  @keyframes in {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
