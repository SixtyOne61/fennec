<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import Palette from "./components/Palette.svelte";
  import Picker from "./components/Picker.svelte";
  import CloseProjectDialog from "./components/CloseProjectDialog.svelte";
  import DefinitionPicker from "./components/DefinitionPicker.svelte";
  import LocationPicker from "./components/LocationPicker.svelte";
  import Outline from "./components/Outline.svelte";
  import SymbolSearch from "./components/SymbolSearch.svelte";
  import QuickOpen from "./components/QuickOpen.svelte";
  import SettingsDialog from "./components/SettingsDialog.svelte";
  import Toasts from "./components/Toasts.svelte";
  import Welcome from "./components/Welcome.svelte";
  import Workspace from "./components/Workspace.svelte";
  import { showAskedFiles, openDropped, openPath, rememberCommand, runCommand } from "./lib/actions.svelte";
  import { setLanguage } from "./lib/i18n.svelte";
  import { api } from "./lib/ipc";
  import { actionsFor, isTextField, pickAction, typesAltGrCharacter } from "./lib/keys";
  import { overlays, shortcutUnderModal } from "./lib/overlays";
  import { app, applyBootstrap, applySettings, closeModal, handleBatch, modalKind, moduleEnabled, openViewerFind, showError } from "./lib/state.svelte";
  import { defaultTab } from "./lib/tabs";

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
  const attachOpen = $derived(app.modal?.kind === "attach" && moduleEnabled("debug"));
  const AttachPicker = $derived(attachOpen ? import("./modules/debug/AttachPicker.svelte") : null);

  // The open modal is the overlay stack's bottom entry; a new one replaces it
  // and closes the popovers (`overlays.push`).
  $effect(() => {
    const kind = app.modal?.kind;
    if (!kind) return;
    return overlays.push({
      id: `modal:${kind}`,
      modal: true,
      // A clean that runs keeps its dialog open (`closeModal`).
      close: () => {
        closeModal();
        return app.modal == null;
      },
    });
  });

  /** Runs a bound action unless the open modal holds it (`shortcutUnderModal`); `remember`: one of the palette's recent commands. */
  function runShortcut(action: string, remember = false) {
    const verdict = shortcutUnderModal(action, modalKind());
    if (verdict === "ignore") return;
    overlays.closePopovers();
    if (verdict === "close") closeModal();
    else if (runCommand(action) && remember) rememberCommand(action);
  }

  function onKey(e: KeyboardEvent) {
    // Shortcut capture in Settings handles its own keys.
    if ((e.target as HTMLElement)?.closest?.("[data-capture-keys]")) return;
    if (e.key === "Escape") {
      // Only the topmost overlay closes (a popover over Settings: the popover).
      if (!e.defaultPrevented && overlays.escape()) e.preventDefault();
      return;
    }
    // AltGr+E types € in a field: not Ctrl+Alt+E.
    if (typesAltGrCharacter(e) && isTextField(e.target)) return;
    // F5 is Continue while a debug session is paused, Play otherwise.
    const action = pickAction(actionsFor(e, app.keybindings), app.debugPhase);
    if (action) {
      // Prevented even when held by a modal: F5 must not reload the window.
      e.preventDefault();
      runShortcut(action, true);
      return;
    }
    // Ctrl+F outside the code (CodeMirror handles it, and prevents the default,
    // when the code or its find bar has the focus): the viewer's find bar, never
    // the webview's own find-in-page bar. Not under a modal.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "f" && !e.defaultPrevented) {
      e.preventDefault();
      if (!app.modal) openViewerFind();
    }
  }

  // Mouse back / forward buttons. Handled on mouseup, where the webview would
  // otherwise navigate its own history.
  function onMouseUp(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    e.preventDefault();
    runShortcut(e.button === 3 ? "navigate_back" : "navigate_forward");
  }

  // The webview's own menu (Back, Refresh, Print…) never shows: Fennec's
  // menus call preventDefault themselves; text fields keep theirs (cut, paste).
  function onContextMenu(e: MouseEvent) {
    if (!isTextField(e.target)) e.preventDefault();
  }

  function startModules() {
    if (moduleEnabled("ai")) void import("./lib/ai.svelte").then((m) => m.startAi());
    if (moduleEnabled("debug")) void import("./lib/debug.svelte").then((m) => m.startDebug());
  }

  async function reloadSettings() {
    applySettings(await api.bootstrap());
    startModules();
    // The debug module turned off: its console tab goes away.
    if (app.tab === "debug" && !moduleEnabled("debug")) app.tab = defaultTab(app.project?.info.provider);
  }

  onMount(() => {
    const unlisten: Array<() => void> = [];
    (async () => {
      try {
        const boot = await api.bootstrap();
        applyBootstrap(boot);
        startModules();
        // Settings imported from a file, in this window or another.
        unlisten.push(await getCurrentWebviewWindow().listen("settings-imported", () => void reloadSettings().catch(showError)));
        await api.subscribe(handleBatch);
        if (boot.pendingPath) await openPath(boot.pendingPath);
        // A later `fennec <file>:<line>` routed to this window.
        // Listened on this window only: a global `listen` hears events sent to any window.
        unlisten.push(await getCurrentWebviewWindow().listen("open-at", () => void showAskedFiles().catch(showError)));
        // Those of this launch, and those that came while the project opened.
        await showAskedFiles();
      } catch (e) {
        showError(e);
      }
      const win = getCurrentWindow();
      unlisten.push(await win.onFocusChanged(({ payload }) => (app.focused = payload)));
      unlisten.push(
        await getCurrentWebview().onDragDropEvent((e) => {
          if (e.payload.type === "drop" && e.payload.paths.length) void openDropped(e.payload.paths);
        }),
      );
    })();
    return () => unlisten.forEach((f) => f());
  });
</script>

<svelte:window oncontextmenu={onContextMenu} onkeydown={onKey} onmouseup={onMouseUp} onauxclick={(e) => (e.button === 3 || e.button === 4) && e.preventDefault()} />

{#if app.ready}
  {#if app.project || app.plainRoot}
    <Workspace />
  {:else}
    <Welcome />
  {/if}
{/if}

<!-- At most one modal (`app.modal`). -->
{#if app.modal?.kind === "projectPicker"}<Picker />{/if}
{#if app.modal?.kind === "palette"}<Palette />{/if}
{#if app.modal?.kind === "quickOpen" && (app.project || app.plainRoot)}<QuickOpen />{/if}
{#if app.modal?.kind === "symbolSearch" && app.index}<SymbolSearch />{/if}
{#if app.modal?.kind === "outline" && app.index}<Outline />{/if}
{#if app.modal?.kind === "definitionPicker"}<DefinitionPicker />{/if}
{#if app.modal?.kind === "locationPicker"}<LocationPicker />{/if}
{#if AttachPicker}{#await AttachPicker then m}<m.default />{/await}{/if}
{#if app.modal?.kind === "settings"}<SettingsDialog />{/if}
{#if app.modal?.kind === "closeProject"}<CloseProjectDialog />{/if}
<Toasts />
