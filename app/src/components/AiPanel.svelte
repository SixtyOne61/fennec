<script lang="ts">
  // The AI side panel: what is being explained and its answer, streaming in
  // as Markdown. One answer at a time, no history.
  import { tick } from "svelte";
  import { statusLabel } from "../lib/aiInstall";
  import { copyAnswer, customEndpoint, enableExplanations, explanation, openCitation, resumeWhenReady, stopExplanation } from "../lib/explain.svelte";
  import { explanationsReady, isBusy, isLoadingModel, offerLabel } from "../lib/explain";
  import { language, t } from "../lib/i18n.svelte";
  import { app } from "../lib/state.svelte";
  import Icon from "./Icon.svelte";
  import Markdown from "./Markdown.svelte";

  const s = $derived(explanation.s);
  const busy = $derived(isBusy(s));
  const loadingModel = $derived(isLoadingModel(s, app.llmRuntime?.state));
  const errorText = $derived(
    s.error
      ? s.error.code === "failed" || s.error.code === "invalidEndpoint" || s.error.code === "noContext"
        ? `${t(`explain.error.${s.error.code}`)} ${s.error.message}`
        : t(`explain.error.${s.error.code}`)
      : "",
  );

  // With the option off: one button that turns it on (and downloads the model).
  const endpoint = $derived(customEndpoint());
  const offerText = $derived(offerLabel(endpoint, app.aiInstall, t, language()));
  const download = $derived(statusLabel(app.aiInstall, t));
  // The option was just turned on: send the request once its model is there.
  $effect(() => {
    if (s.status === "waitingModel" && explanationsReady(app.aiInstall)) resumeWhenReady();
  });

  // Follow the answer while it grows, unless the reader scrolled up.
  let body: HTMLElement | undefined = $state();
  let pinned = true;
  function onScroll() {
    if (body) pinned = body.scrollHeight - body.scrollTop - body.clientHeight < 40;
  }
  $effect(() => {
    void s.text;
    if (pinned && body) void tick().then(() => body && (body.scrollTop = body.scrollHeight));
  });
  // A new request starts at the top.
  $effect(() => {
    void s.id;
    pinned = true;
    if (body) body.scrollTop = 0;
  });
</script>

<aside class="panel" aria-label={t("explain.title")}>
  <header>
    <Icon name="sparkles" size={15} />
    <h2>{t("explain.title")}</h2>
    {#if s.text}
      <button class="btn ghost small" onclick={(e) => copyAnswer(e.currentTarget)} title={t("explain.copyHint")}><Icon name="copy" size={12} />{t("explain.copy")}</button>
    {/if}
    {#if busy}
      <button class="btn small" onclick={stopExplanation} title={t("explain.stop")}><Icon name="stop" size={12} />{t("explain.stop")}</button>
    {/if}
    <button class="btn ghost small close" onclick={() => (app.layout.aiPanelOpen = false)} title={t("explain.close")} aria-label={t("explain.close")}>
      <Icon name="x" size={14} />
    </button>
  </header>

  {#if s.status === "idle"}
    <p class="empty">{t("explain.empty")}</p>
  {:else}
    <div class="target" title={s.title}>
      {#if s.kind}<span class="kind">{t(`explain.kind.${s.kind}`)}</span>{/if}
      <span class="title mono">{s.title}</span>
    </div>
    <div class="body" bind:this={body} onscroll={onScroll} aria-live="polite" aria-busy={busy}>
      {#if s.status === "off"}
        <div class="offer">
          <p>{t(endpoint.trim() ? "explain.offerEndpoint" : "explain.offer")}</p>
          <button class="btn primary" onclick={enableExplanations}><Icon name="sparkles" size={14} />{offerText}</button>
        </div>
      {:else if s.status === "waitingModel"}
        <p class="state"><span class="spinner" aria-hidden="true"></span>{download ?? t("explain.waiting")}</p>
        {#if app.aiInstall?.error}
          <p class="state error" role="alert"><Icon name="error" size={14} />{app.aiInstall.error}</p>
        {:else}
          <p class="state faint">{t("explain.waitingHint")}</p>
        {/if}
      {/if}
      {#if s.status === "starting"}
        <p class="state"><span class="spinner" aria-hidden="true"></span>{loadingModel ? t("explain.loading") : t("explain.preparing")}</p>
      {/if}
      {#if s.text}
        <Markdown text={s.text} open={openCitation} />
      {/if}
      {#if s.status === "generating"}
        <p class="state"><span class="spinner" aria-hidden="true"></span>{t("explain.generating")}</p>
      {:else if s.status === "stopped"}
        <p class="state faint">{t("explain.stopped")}</p>
      {:else if s.status === "error"}
        <p class="state error" role="alert"><Icon name="error" size={14} />{errorText}</p>
      {/if}
      {#if s.truncated && s.text}
        <p class="state faint">{t("explain.truncated")}</p>
      {/if}
    </div>
    {#if s.status !== "off" && s.status !== "waitingModel"}<footer>{t("explain.disclaimer")}</footer>{/if}
  {/if}
</aside>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    height: 100%;
    background: var(--bg-elev);
    border-left: 1px solid var(--border);
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px 6px 12px;
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 12px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .close {
    padding: 2px 4px;
  }
  .target {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 8px 12px 0;
    min-width: 0;
  }
  .kind {
    flex: none;
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 10px 12px;
  }
  .empty {
    margin: 0;
    padding: 16px 12px;
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1.5;
  }
  .offer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--text-muted);
  }
  .offer p {
    margin: 0;
  }
  .state {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 6px 0;
    font-size: 12px;
    color: var(--text-muted);
  }
  .state.faint {
    color: var(--text-faint);
  }
  .state.error {
    color: var(--err);
    align-items: flex-start;
    overflow-wrap: anywhere;
  }
  footer {
    padding: 6px 12px;
    border-top: 1px solid var(--border);
    font-size: 11px;
    color: var(--text-faint);
  }
  .spinner {
    flex: none;
    width: 10px;
    height: 10px;
    border: 2px solid var(--accent);
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation-duration: 3s;
    }
  }
</style>
