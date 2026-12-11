<script lang="ts">
  import { AGENT_LABELS, agentTemplate } from "../lib/agent";
  import { language, t } from "../lib/i18n.svelte";
  import { api, type AgentPreset, type EditorPreset, type McpInfo, type ModuleView, type Settings } from "../lib/ipc";
  import { comboFromEvent } from "../lib/keys";
  import { app, closeModal, moduleEnabled, showError } from "../lib/state.svelte";
  import { defaultTab } from "../lib/tabs";

  type Section = "general" | "files" | "notifications" | "modules" | "keybindings";
  let section = $state<Section>("general");
  let capturing = $state<string | null>(null);

  const s = $derived(app.settings!);
  const presets: EditorPreset[] = ["vscode", "rider", "visualstudio", "notepadplusplus", "sublime", "custom"];
  const presetLabel: Record<EditorPreset, string> = {
    vscode: "Visual Studio Code",
    rider: "JetBrains Rider",
    visualstudio: "Visual Studio",
    notepadplusplus: "Notepad++",
    sublime: "Sublime Text",
    custom: "Custom",
  };
  const agentPresets: Exclude<AgentPreset, "none">[] = ["claude", "codex", "custom"];

  async function save() {
    try {
      await api.saveSettings($state.snapshot(app.settings) as Settings);
    } catch (e) {
      showError(e);
    }
  }

  let mcpInfo = $state<McpInfo | null>(null);
  $effect(() => {
    if (section === "general" && s.general.mcp && !mcpInfo) void refreshMcp();
  });

  async function refreshMcp() {
    try {
      mcpInfo = await api.mcpInfo();
    } catch (e) {
      showError(e);
    }
  }

  async function setMcp(enabled: boolean) {
    s.general.mcp = enabled;
    await save();
    await refreshMcp();
  }

  async function setContextMenu(enabled: boolean) {
    try {
      // The Explorer entry is labelled in the UI language at the time it is added.
      app.contextMenu = await api.setContextMenu(enabled, language() === "fr" ? "Ouvrir avec Fennec" : "Open with Fennec");
    } catch (e) {
      showError(e);
    }
  }

  /** Why `m` cannot be toggled, in the UI language; the backend checks the same rules. */
  function blockedReason(m: ModuleView): string | null {
    const name = (id: string) => {
      const other = app.modules.find((o) => o.manifest.id === id);
      return other ? t(other.manifest.name) : id;
    };
    if (!m.enabled) {
      const dep = m.manifest.dependencies.find((d) => !app.modules.some((o) => o.manifest.id === d && o.enabled));
      return dep ? t("modules.needs", { module: t(m.manifest.name), dependency: name(dep) }) : null;
    }
    const user = app.modules.find((o) => o.enabled && o.manifest.dependencies.includes(m.manifest.id));
    return user ? t("modules.required", { module: t(m.manifest.name), user: t(user.manifest.name) }) : null;
  }

  async function toggleModule(m: ModuleView, input: HTMLInputElement) {
    const blocked = blockedReason(m);
    if (blocked) {
      input.checked = m.enabled;
      showError(blocked);
      return;
    }
    try {
      app.modules = await api.setModuleEnabled(m.manifest.id, !m.enabled);
      if (m.manifest.id === "ai" && !m.enabled) void import("../lib/ai.svelte").then((a) => a.startAi());
      if (m.manifest.id === "debug") {
        if (!m.enabled) void import("../lib/debug.svelte").then((d) => d.startDebug());
        // Off: its console tab goes away.
        else if (app.tab === "debug") app.tab = defaultTab(app.project?.info.provider);
      }
    } catch (e) {
      showError(e);
    }
  }

  async function setModuleValue(m: ModuleView, key: string, value: unknown) {
    try {
      m.values[key] = await api.setModuleSetting(m.manifest.id, key, value);
    } catch (e) {
      showError(e);
    }
  }

  function capture(e: KeyboardEvent, action: string) {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      capturing = null;
      return;
    }
    const combo = comboFromEvent(e);
    if (!combo) return;
    app.keybindings[action] = combo;
    app.settings!.keybindings = { ...app.settings!.keybindings, [action]: combo };
    capturing = null;
    void save();
  }

  const sections: Section[] = ["general", "files", "notifications", "modules", "keybindings"];

  // Exclusion globs, one per line. Saving applies them to every open window.
  function setGlobs(key: "exclude" | "fuzzy_exclude", text: string) {
    const globs = text.split("\n").map((l) => l.trim()).filter(Boolean);
    if (globs.join("\n") === s.files[key].join("\n")) return;
    s.files[key] = globs;
    void save();
  }
</script>

<div class="modal-backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && closeModal("settings")}>
  <div class="modal settings" role="dialog" aria-modal="true" aria-labelledby="settings-title">
    <header id="settings-title">{t("settings.title")}</header>
    <div class="layout">
      <nav>
        {#each sections as sec (sec)}
          <button aria-current={section === sec} onclick={() => (section = sec)}>{t(`settings.${sec}`)}</button>
        {/each}
      </nav>
      <div class="body">
        {#if section === "general"}
          <label class="field">
            <span>{t("settings.language")}</span>
            <select bind:value={s.general.language} onchange={save}>
              <option value="auto">{t("settings.auto")}</option>
              <option value="en">English</option>
              <option value="fr">Français</option>
            </select>
          </label>
          <label class="field">
            <span>{t("settings.theme")}</span>
            <select bind:value={s.general.theme} onchange={save}>
              <option value="auto">{t("settings.auto")}</option>
              <option value="light">{t("settings.light")}</option>
              <option value="dark">{t("settings.dark")}</option>
            </select>
          </label>
          <label class="field">
            <span>{t("settings.accent")}</span>
            <select bind:value={s.general.accent} onchange={save}>
              <option value="blue">{t("settings.accent.blue")}</option>
              <option value="klein">{t("settings.accent.klein")}</option>
              <option value="teal">{t("settings.accent.teal")}</option>
              <option value="indigo">{t("settings.accent.indigo")}</option>
            </select>
          </label>
          <label class="field">
            <span>{t("settings.externalEditor")}</span>
            <select bind:value={s.general.external_editor.preset} onchange={save}>
              {#each presets as p (p)}<option value={p}>{presetLabel[p]}</option>{/each}
            </select>
          </label>
          {#if s.general.external_editor.preset === "custom"}
            <label class="field">
              <span>{t("settings.externalCommand")}</span>
              <input type="text" class="mono" bind:value={s.general.external_editor.command} onchange={save} placeholder={'"C:\\Tools\\editor.exe" "{file}" -l {line}'} />
            </label>
          {/if}
          {#if app.platform === "windows"}
            <label class="check">
              <input type="checkbox" checked={app.contextMenu} onchange={(e) => setContextMenu(e.currentTarget.checked)} />
              {t("settings.contextMenu")}
            </label>
          {/if}
          <label class="check">
            <input type="checkbox" checked={s.general.mcp} onchange={(e) => setMcp(e.currentTarget.checked)} />
            {t("settings.mcp")}
          </label>
          <label class="field">
            <span>{t("settings.agent")}</span>
            <select bind:value={s.general.external_agent.preset} onchange={save}>
              <option value="none">{t("settings.agentNone")}</option>
              {#each agentPresets as p (p)}<option value={p}>{AGENT_LABELS[p]}</option>{/each}
            </select>
          </label>
          {#if s.general.external_agent.preset === "custom"}
            <label class="field">
              <span>{t("settings.agentCommand")}</span>
              <input type="text" class="mono" bind:value={s.general.external_agent.command} onchange={save} placeholder={'"C:\\Tools\\agent.exe" --message-file {contextFile}'} />
            </label>
          {/if}
          {#if s.general.external_agent.preset !== "none"}
            <div class="stack">
              <small class="muted">{t("settings.agentHint")}</small>
              {#if s.general.external_agent.preset !== "custom"}
                <input type="text" class="mono" readonly value={agentTemplate(s.general.external_agent)} onfocus={(e) => e.currentTarget.select()} />
              {/if}
            </div>
          {/if}
          {#if s.general.mcp && mcpInfo}
            <div class="stack">
              <small class="muted">{t("settings.mcpHint")}</small>
              <input type="text" class="mono" readonly value={mcpInfo.command} onfocus={(e) => e.currentTarget.select()} />
              {#if mcpInfo.error}<small class="error">{t("settings.mcpError", { error: mcpInfo.error })}</small>{/if}
            </div>
          {/if}
        {:else if section === "files"}
          <label class="stack">
            <span>{t("settings.files.exclude")}</span>
            <textarea class="mono" rows="6" spellcheck="false" value={s.files.exclude.join("\n")}
              onchange={(e) => setGlobs("exclude", e.currentTarget.value)}></textarea>
            <small class="muted">{t("settings.files.excludeHint")}</small>
          </label>
          <label class="stack">
            <span>{t("settings.files.fuzzyExclude")}</span>
            <textarea class="mono" rows="3" spellcheck="false" value={s.files.fuzzy_exclude.join("\n")}
              onchange={(e) => setGlobs("fuzzy_exclude", e.currentTarget.value)}></textarea>
            <small class="muted">{t("settings.files.fuzzyExcludeHint")}</small>
          </label>
        {:else if section === "notifications"}
          <label class="check"><input type="checkbox" bind:checked={s.notifications.toast} onchange={save} />{t("settings.toast")}</label>
          <label class="check"><input type="checkbox" bind:checked={s.notifications.os} onchange={save} />{t("settings.os")}</label>
          <label class="field">
            <span>{t("settings.osMin")}</span>
            <select bind:value={s.notifications.os_min_severity} onchange={save} disabled={!s.notifications.os}>
              <option value="error">{t("severity.error")}</option>
              <option value="warning">{t("severity.warning")}</option>
            </select>
          </label>
          {#if moduleEnabled("debug")}
            <label class="check">
              <input type="checkbox" bind:checked={s.notifications.focus_on_debug_stop} onchange={save} />{t("settings.focusOnDebugStop")}
            </label>
          {/if}
        {:else if section === "modules"}
          {#each app.modules as m (m.manifest.id)}
            <section class="module" class:off={!m.enabled}>
              <label class="check title">
                <input type="checkbox" checked={m.enabled} onchange={(e) => toggleModule(m, e.currentTarget)} />
                <strong>{t(m.manifest.name)}</strong>
              </label>
              <p class="muted">{t(m.manifest.description)}</p>
              {#if m.enabled}
                {#each m.schema.filter((f) => !f.hidden) as f (f.key)}
                  {@const label = t(`modules.${m.manifest.id}.${f.key}`)}
                  {#if f.kind.type === "bool"}
                    <label class="check"><input type="checkbox" checked={m.values[f.key] === true} onchange={(e) => setModuleValue(m, f.key, e.currentTarget.checked)} />{label}</label>
                    {#if m.manifest.id === "ai" && (f.key === "semantic_search" || f.key === "explanations")}
                      {#await import("../modules/ai/AiOptionStatus.svelte") then AiOptionStatus}
                        <AiOptionStatus.default feature={f.key} />
                      {/await}
                    {/if}
                  {:else if f.kind.type === "choice"}
                    <label class="field">
                      <span>{label}</span>
                      <select value={m.values[f.key]} onchange={(e) => setModuleValue(m, f.key, e.currentTarget.value)}>
                        {#each f.kind.options as o (o)}<option value={o}>{t(`modules.${m.manifest.id}.${f.key}.${o}`)}</option>{/each}
                      </select>
                    </label>
                  {:else if f.kind.type === "int"}
                    <label class="field">
                      <span>{label}</span>
                      <input type="number" min={f.kind.min} max={f.kind.max} value={m.values[f.key]} onchange={(e) => setModuleValue(m, f.key, Number(e.currentTarget.value))} />
                    </label>
                  {:else}
                    {@const phKey = `modules.${m.manifest.id}.${f.key}.placeholder`}
                    {@const placeholder = t(phKey) === phKey ? "" : t(phKey)}
                    <!-- The model name means nothing without a server address: greyed out until one is typed. -->
                    {@const disabled = m.manifest.id === "ai" && f.key === "custom_endpoint_model" && !String(m.values["custom_endpoint"] ?? "").trim()}
                    <label class="field">
                      <span>{label}</span>
                      <input type="text" value={m.values[f.key]} {placeholder} {disabled} onchange={(e) => setModuleValue(m, f.key, e.currentTarget.value)} />
                    </label>
                  {/if}
                {/each}
              {/if}
            </section>
          {/each}
        {:else}
          <p class="muted">{t("settings.keybindings.hint")}</p>
          <table>
            <tbody>
              {#each Object.entries(app.keybindings) as [action, combo] (action)}
                <tr>
                  <td>{t(`action.${action}`)}</td>
                  <td>
                    <button class="kbd" data-capture-keys class:capturing={capturing === action}
                      onclick={() => (capturing = action)} onkeydown={(e) => capturing === action && capture(e, action)}
                      onblur={() => capturing === action && (capturing = null)}>
                      {capturing === action ? t("settings.pressKeys") : combo || t("settings.unbound")}
                    </button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    </div>
    <footer><button class="btn" onclick={() => closeModal("settings")}>{t("settings.close")}</button></footer>
  </div>
</div>

<style>
  .settings {
    width: min(760px, calc(100vw - 32px));
    height: min(560px, 80vh);
  }
  .layout {
    display: grid;
    grid-template-columns: 170px 1fr;
    min-height: 0;
    flex: 1;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 8px;
    border-right: 1px solid var(--border);
  }
  nav button {
    text-align: left;
    border: 0;
    background: none;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    color: var(--text-muted);
  }
  nav button[aria-current="true"] {
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 18px;
  }
  .field {
    display: grid;
    grid-template-columns: 220px 1fr;
    align-items: center;
    gap: 12px;
  }
  .stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .stack small {
    font-size: 12px;
  }
  .stack small.error {
    color: var(--err);
  }
  textarea {
    resize: vertical;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-elev);
    user-select: text;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    cursor: pointer;
  }
  .module {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .module.off {
    opacity: 0.7;
  }
  .module p {
    margin: 0;
    font-size: 12px;
  }
  table {
    border-collapse: collapse;
  }
  td {
    padding: 4px 8px 4px 0;
  }
  .kbd {
    font-family: var(--font-mono);
    font-size: 12px;
    min-width: 130px;
    height: 26px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    cursor: pointer;
  }
  .kbd.capturing {
    border-color: var(--accent);
    color: var(--accent);
  }
  @media (max-width: 640px) {
    .layout {
      grid-template-columns: 1fr;
    }
    nav {
      flex-direction: row;
      border-right: 0;
      border-bottom: 1px solid var(--border);
      overflow-x: auto;
    }
    .field {
      grid-template-columns: 1fr;
    }
  }
</style>
