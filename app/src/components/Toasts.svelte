<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { app, dismissToast, holdToast } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";

  const icon = { crash: "crash", error: "error", warning: "warning", info: "info" } as const;

  /** Newest at the top, under the toolbar. */
  const list = $derived([...app.toasts].reverse());

  /** Toasts whose message is cut at 3 lines, and those the user expanded. */
  let clamped = $state<Record<number, boolean>>({});
  let expanded = $state<Record<number, boolean>>({});

  /** Watches whether the message is cut by the line clamp. */
  function clampWatch(node: HTMLElement, id: number) {
    const check = () => {
      const cut = node.scrollHeight > node.clientHeight + 1;
      if (clamped[id] !== cut && !expanded[id]) clamped[id] = cut;
    };
    const ro = new ResizeObserver(check);
    ro.observe(node);
    check();
    return {
      destroy() {
        ro.disconnect();
        delete clamped[id];
        delete expanded[id];
      },
    };
  }

  function focusOut(e: FocusEvent, id: number) {
    const to = e.relatedTarget as Node | null;
    if (!to || !(e.currentTarget as HTMLElement).contains(to)) holdToast(id, "focus", false);
  }
</script>

<!-- Hidden while the history is open: it shows them, and they wait there. -->
<div class="toasts" aria-live="polite" hidden={app.toastHistoryOpen}>
  {#each list as x (x.id)}
    <div
      class="toast sev-{x.severity}"
      role={x.severity === "crash" || x.severity === "error" ? "alert" : "status"}
      onmouseenter={() => holdToast(x.id, "hover", true)}
      onmouseleave={() => holdToast(x.id, "hover", false)}
      onfocusin={() => holdToast(x.id, "focus", true)}
      onfocusout={(e) => focusOut(e, x.id)}
    >
      <span class="ic sev-{x.severity}"><Icon name={icon[x.severity]} size={18} /></span>
      <div class="text">
        <strong>{x.title}</strong>
        {#if x.message}
          <span class="msg" class:open={expanded[x.id]} use:clampWatch={x.id}>{x.message}</span>
          {#if clamped[x.id] || expanded[x.id]}
            <button class="more" onclick={() => (expanded[x.id] = !expanded[x.id])} aria-expanded={!!expanded[x.id]}>
              {expanded[x.id] ? t("toast.showLess") : t("toast.showMore")}
            </button>
          {/if}
        {/if}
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
    /* Top right of the workspace, under the toolbar (46 px + border): never
       over the console's bottom-right controls or the side panels' bottom. */
    right: 16px;
    top: 56px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 60;
    width: min(420px, calc(100vw - 32px));
    max-height: calc(100vh - 96px);
    overflow-y: auto;
    /* The column's empty space lets clicks through to the workspace. */
    pointer-events: none;
  }
  .toasts[hidden] {
    display: none;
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
    pointer-events: auto;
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
  .msg.open {
    display: block;
    max-height: 40vh;
    overflow-y: auto;
  }
  .more {
    align-self: flex-start;
    padding: 2px 0 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .more:hover {
    text-decoration: underline;
  }
  .actions {
    display: flex;
    gap: 4px;
  }
  @keyframes in {
    from {
      transform: translateY(-8px);
      opacity: 0;
    }
  }
</style>
