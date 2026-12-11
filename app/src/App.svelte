<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import Palette from "./components/Palette.svelte";
  import Picker from "./components/Picker.svelte";
  import DefinitionPicker from "./components/DefinitionPicker.svelte";
  import LocationPicker from "./components/LocationPicker.svelte";
  import Outline from "./components/Outline.svelte";
  import SymbolSearch from "./components/SymbolSearch.svelte";
  import QuickOpen from "./components/QuickOpen.svelte";
  import SettingsDialog from "./components/SettingsDialog.svelte";
  import Toasts from "./components/Toasts.svelte";
  import Welcome from "./components/Welcome.svelte";
  import Workspace from "./components/Workspace.svelte";
  import { openAt, openPath, runCommand } from "./lib/actions.svelte";
  import { setLanguage } from "./lib/i18n.svelte";
  import { api, type FileGoto } from "./lib/ipc";
  import { actionsFor, isTextField, pickAction, typesAltGrCharacter } from "./lib/keys";
  import { app, applyBootstrap, handleBatch, moduleEnabled, openViewerFind, showError } from "./lib/state.svelte";

  // Theme, accent and language follow settings (and the OS when set to auto).
  $effect(() => {
    const s = app.settings?.general;
    if (!s) return;
    setLanguage(s.language);
    if (s.theme === "auto") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = s.theme;
    // Blue is the base palette; other accents override it (app.css).
    if (!s.accent || s.accent === "blue") delete document.documentElement.dataset.accent;
    else document.documentElement.dataset.accent = s.accent;
  });

  /** Module `debug`: "Attach to process…", loaded only while open. */
  const AttachPicker = $derived(app.attachPicker && moduleEnabled("debug") ? import("./modules/debug/AttachPicker.svelte") : null);

  function onKey(e: KeyboardEvent) {
    // Shortcut capture in Settings handles its own keys.
    if ((e.target as HTMLElement)?.closest?.("[data-capture-keys]")) return;
    if (e.key === "Escape") {
      if (app.paletteOpen) app.paletteOpen = false;
      else if (app.quickOpen) app.quickOpen = false;
      else if (app.symbolSearch) app.symbolSearch = false;
      else if (app.outlineOpen) app.outlineOpen = false;
      else if (app.definitionPicker) app.definitionPicker = null;
      else if (app.locationPicker) app.locationPicker = null;
      else if (app.attachPicker) app.attachPicker = false;
      else if (app.settingsOpen) app.settingsOpen = false;
      else if (app.picker) app.picker = null;
      return;
    }
    // AltGr+E types € in a field: not Ctrl+Alt+E.
    if (typesAltGrCharacter(e) && isTextField(e.target)) return;
    // F5 is Continue while a debug session is paused, Play otherwise.
    const action = pickAction(actionsFor(e, app.keybindings), app.debugPhase);
    if (action) {
      e.preventDefault();
      runCommand(action);
      return;
    }
    // Ctrl+F outside the code (CodeMirror handles it, and prevents the default,
    // when the code or its find bar has the focus): the viewer's find bar, never
    // the webview's own find-in-page bar.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "f" && !e.defaultPrevented) {
      e.preventDefault();
      openViewerFind();
    }
  }

  // Mouse back / forward buttons. Handled on mouseup, where the webview would
  // otherwise navigate its own history.
  function onMouseUp(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    runCommand(e.button === 3 ? "navigate_back" : "navigate_forward");
  }

  onMount(() => {
    const unlisten: Array<() => void> = [];
    (async () => {
      try {
        const boot = await api.bootstrap();
        applyBootstrap(boot);
        if (moduleEnabled("ai")) void import("./lib/ai.svelte").then((m) => m.startAi());
        if (moduleEnabled("debug")) void import("./lib/debug.svelte").then((m) => m.startDebug());
        await api.subscribe(handleBatch);
        if (boot.pendingPath) await openPath(boot.pendingPath);
        if (boot.pendingGoto) openAt(boot.pendingGoto);
        // A later `fennec <file>:<line>` routed to this window.
        // Listened on this window only: a global `listen` hears events sent to any window.
        unlisten.push(await getCurrentWebviewWindow().listen<FileGoto>("open-at", (e) => openAt(e.payload)));
      } catch (e) {
        showError(e);
      }
      const win = getCurrentWindow();
      unlisten.push(await win.onFocusChanged(({ payload }) => (app.focused = payload)));
      unlisten.push(
        await getCurrentWebview().onDragDropEvent((e) => {
          if (e.payload.type === "drop" && e.payload.paths.length) void openPath(e.payload.paths[0]);
        }),
      );
    })();
    return () => unlisten.forEach((f) => f());
  });
</script>

<svelte:window onkeydown={onKey} onmouseup={onMouseUp} onauxclick={(e) => (e.button === 3 || e.button === 4) && e.preventDefault()} />

{#if app.ready}
  {#if app.project || app.plainRoot}
    <Workspace />
  {:else}
    <Welcome />
  {/if}
{/if}

{#if app.picker}<Picker />{/if}
{#if app.paletteOpen}<Palette />{/if}
{#if app.quickOpen && (app.project || app.plainRoot)}<QuickOpen />{/if}
{#if app.symbolSearch && app.index}<SymbolSearch />{/if}
{#if app.outlineOpen && app.index}<Outline />{/if}
{#if app.definitionPicker}<DefinitionPicker />{/if}
{#if app.locationPicker}<LocationPicker />{/if}
{#if AttachPicker}{#await AttachPicker then m}<m.default />{/await}{/if}
{#if app.settingsOpen}<SettingsDialog />{/if}
<Toasts />
