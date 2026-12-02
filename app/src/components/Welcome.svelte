<script lang="ts">
  import { openFileDialog, openFolderDialog, openPath } from "../lib/actions.svelte";
  import { t } from "../lib/i18n.svelte";
  import { api } from "../lib/ipc";
  import { app } from "../lib/state.svelte";
  import { checkForUpdates, update, updateLabel } from "../lib/update.svelte";
  import Icon from "./Icon.svelte";

  const kind = (provider: string) => (provider === "unreal" ? "UE" : provider === "dotnet" ? ".NET" : "");

  function shortPath(p: string) {
    const parts = p.replace(/\\/g, "/").split("/");
    return parts.length > 4 ? `…/${parts.slice(-3).join("/")}` : p;
  }

  async function forget(e: MouseEvent, path: string) {
    e.stopPropagation();
    app.recent = await api.forgetRecent(path);
  }
</script>

<main class="welcome">
  <section class="hero">
    <svg class="logo" viewBox="0 0 1024 1024" aria-hidden="true">
      <path d="M206 168 L452 520 L262 600 Z" fill="#f0b46a" />
      <path d="M818 168 L572 520 L762 600 Z" fill="#f0b46a" />
      <path d="M250 262 L404 506 L292 548 Z" fill="#c9673a" />
      <path d="M774 262 L620 506 L732 548 Z" fill="#c9673a" />
      <path d="M262 520 Q512 420 762 520 L512 868 Z" fill="#f0b46a" />
      <path d="M352 640 Q512 600 672 640 L512 868 Z" fill="#fbe7c8" />
      <ellipse cx="420" cy="612" rx="26" ry="34" fill="#1d1916" />
      <ellipse cx="604" cy="612" rx="26" ry="34" fill="#1d1916" />
    </svg>
    <h1>Fennec</h1>
    <p class="muted">{t("app.tagline")}</p>
    <div class="actions">
      <button class="btn primary" onclick={openFolderDialog}><Icon name="folder" />{t("welcome.open")}</button>
      <button class="btn" onclick={openFileDialog}><Icon name="file" />{t("welcome.openFile")}</button>
    </div>
    <p class="faint hint">{t("welcome.drop")}</p>
    <p class="faint hint">{t("welcome.detects")}</p>
  </section>

  <section class="recent">
    <h2>{t("welcome.recent")}</h2>
    {#if app.recent.length === 0}
      <p class="faint">{t("welcome.noRecent")}</p>
    {:else}
      <ul>
        {#each app.recent as r (r.path)}
          <li>
            <button class="item" onclick={() => openPath(r.path)} title={r.path}>
              <span class="kind">{kind(r.provider)}</span>
              <span class="name">{r.name}</span>
              <span class="path faint">{shortPath(r.path)}</span>
            </button>
            <button class="btn ghost icon forget" title={t("welcome.forget")} onclick={(e) => forget(e, r.path)}>
              <Icon name="x" size={14} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  <footer class="faint">
    <span>v{app.version}</span>
    <button class="btn ghost" onclick={checkForUpdates} disabled={update.state !== "idle"}>
      <Icon name="refresh" size={13} />{updateLabel()}
    </button>
  </footer>
</main>

<style>
  .welcome {
    height: 100%;
    display: grid;
    grid-template-columns: minmax(280px, 1fr) minmax(320px, 1.2fr);
    gap: 48px;
    align-items: center;
    padding: 48px max(32px, 8vw);
    position: relative;
  }
  .logo {
    width: 72px;
    height: 72px;
  }
  h1 {
    margin: 8px 0 2px;
    font-size: 28px;
    letter-spacing: -0.02em;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 20px;
    flex-wrap: wrap;
  }
  .hint {
    margin-top: 14px;
    font-size: 12px;
  }
  h2 {
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-muted);
    margin: 0 0 8px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 60vh;
    overflow: auto;
  }
  li {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
  }
  li:hover {
    background: var(--bg-hover);
  }
  .item {
    flex: 1;
    display: grid;
    grid-template-columns: 42px 1fr;
    grid-template-rows: auto auto;
    column-gap: 10px;
    text-align: left;
    background: none;
    border: 0;
    padding: 8px 10px;
    cursor: pointer;
    min-width: 0;
  }
  .kind {
    grid-row: span 2;
    align-self: center;
    font-size: 11px;
    font-weight: 700;
    color: var(--accent);
    background: var(--accent-soft);
    border-radius: var(--radius-sm);
    text-align: center;
    padding: 4px 0;
  }
  .name {
    font-weight: 600;
  }
  .path {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .forget {
    opacity: 0;
    margin-right: 6px;
  }
  li:hover .forget {
    opacity: 1;
  }
  footer {
    position: absolute;
    bottom: 12px;
    right: 16px;
    font-size: 11px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  footer .btn {
    height: 24px;
    font-size: 11px;
    color: var(--text-muted);
  }
  @media (max-width: 760px) {
    .welcome {
      grid-template-columns: 1fr;
      gap: 24px;
      align-content: start;
      padding: 32px 16px;
    }
  }
</style>
