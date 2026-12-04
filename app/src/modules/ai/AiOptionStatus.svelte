<script lang="ts">
  // Under an `ai` option's checkbox: its disk size, the download in
  // progress (with Cancel), or a Download button when files are missing.
  import { cancelAiDownload, downloadAi } from "../../lib/aiActions";
  import { optionHint, percent } from "../../lib/aiInstall";
  import { language, t } from "../../lib/i18n.svelte";
  import type { AiFeature } from "../../lib/ipc";
  import { app } from "../../lib/state.svelte";

  let { feature }: { feature: AiFeature } = $props();

  const status = $derived(app.aiInstall);
  const mine = $derived(status?.features.find((f) => f.feature === feature));
  const busy = $derived(!!status?.progress && !!mine?.wanted && !mine.ready);
  const pct = $derived(status ? percent(status) : null);
</script>

{#if status && mine}
  <div class="ai-option">
    {#if busy}
      <div class="row">
        <progress max="100" value={pct ?? 0}></progress>
        <span class="muted">{pct ?? 0} %</span>
        <button class="btn ghost" onclick={cancelAiDownload}>{t("ai.cancel")}</button>
      </div>
    {:else}
      <div class="row">
        <span class="muted">{optionHint(status, feature, t, language())}</span>
        {#if mine.wanted && !mine.ready}
          <button class="btn" onclick={downloadAi}>{t("ai.download")}</button>
        {/if}
      </div>
      {#if mine.wanted && !mine.ready && status.error}
        <span class="sev-error">{t("ai.failed", { reason: status.error })}</span>
      {/if}
    {/if}
    {#if feature === "semantic_search" && status.pendingDeletes > 0}
      <span class="muted">{t("ai.pendingDeletes")}</span>
    {/if}
  </div>
{/if}

<style>
  .ai-option {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: -4px 0 0 24px;
    font-size: 12px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  progress {
    flex: 1;
    max-width: 240px;
    height: 6px;
    accent-color: var(--accent);
  }
</style>
