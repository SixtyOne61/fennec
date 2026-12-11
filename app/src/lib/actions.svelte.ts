// User actions, shared by the toolbar, keyboard shortcuts and the palette.
import { ask, open as openDialog } from "@tauri-apps/plugin-dialog";
import { t } from "./i18n.svelte";
import { api, type Action, type Candidate, type FileGoto, type Outcome } from "./ipc";
import {
  canAskProject,
  canExplainFile,
  canExplainProblem,
  canExplainSymbol,
  explainActiveFile,
  explainSelectedProblem,
  explainSymbolAtCursor,
} from "./explain.svelte";
import { checkForUpdates } from "./update.svelte";
import {
  app,
  applyOpened,
  moduleEnabled,
  applyPlainFolder,
  canNavigateBack,
  canNavigateForward,
  closeViewerTab,
  navigate,
  navigateBack,
  navigateForward,
  previousViewerTab,
  resetProject,
  showError,
  stepSelectedProblem,
  toast,
  toggleViewerPin,
  openModal,
  closeModal,
} from "./state.svelte";

const PROJECT_EXTENSIONS = ["uproject", "sln", "slnx", "csproj", "fsproj", "vbproj"];

// ------------------------------------------------------------- opening

export async function openPath(path: string) {
  try {
    if (app.project || app.plainRoot) {
      await api.openInNewWindow(path);
      return;
    }
    const r = await api.resolvePath(path);
    if (r.kind === "project") {
      const isFolder = r.candidate.file !== path;
      await openCandidate(r.candidate, isFolder ? path : null);
    } else if (r.kind === "choose") {
      openModal({ kind: "projectPicker", candidates: r.candidates, folder: path });
    } else {
      applyPlainFolder(r.root, await api.openPlainFolder(r.root));
    }
  } catch (e) {
    showError(e);
  }
}

/** `fennec <file>:<line>`: shows the file once a project (or folder) is open in this window. */
export function openAt(g: FileGoto) {
  if (app.project || app.plainRoot) navigate(g.path, g.line, g.column);
}

export async function openCandidate(c: Candidate, folder: string | null) {
  try {
    closeModal("projectPicker");
    applyOpened(await api.openProject(c.file, c.provider, folder));
  } catch (e) {
    showError(e);
  }
}

export async function openFolderDialog() {
  const dir = await openDialog({ directory: true });
  if (typeof dir === "string") await openPath(dir);
}

export async function openFileDialog() {
  const file = await openDialog({ filters: [{ name: "Projects", extensions: PROJECT_EXTENSIONS }] });
  if (typeof file === "string") await openPath(file);
}

/** Plain folder mode: pick the project file to open in this window instead. */
export async function pickProjectFileForPlainFolder() {
  const root = app.plainRoot;
  const file = await openDialog({ defaultPath: root ?? undefined, filters: [{ name: "Projects", extensions: PROJECT_EXTENSIONS }] });
  if (typeof file !== "string") return;
  resetProject();
  await openPath(file);
}

export async function closeProject() {
  await api.closeProject();
  resetProject();
  try {
    app.recent = (await api.bootstrap()).recent;
  } catch {
    /* keep the old list */
  }
}

// --------------------------------------------------------------- build

async function handleOutcome(o: Outcome, retry: (strategy: string) => Promise<Outcome>) {
  if (o === "askLiveCoding") {
    const yes = await ask(t("ask.liveCoding.body"), {
      title: t("ask.liveCoding.title"),
      okLabel: t("ask.liveCoding.yes"),
      cancelLabel: t("ask.liveCoding.no"),
    });
    await retry(yes ? "live_coding" : "cancel");
  }
}

export async function build(action: Action) {
  if (!app.project) return;
  try {
    const o = await api.build(action);
    await handleOutcome(o, (s) => api.build(action, s));
  } catch (e) {
    showError(e);
  }
}

export async function play(buildFirst: boolean) {
  // A second click while the first one is still being handled would start twice.
  if (!app.project || app.launching) return;
  app.launching = true;
  try {
    await api.play(buildFirst);
  } catch (e) {
    showError(e);
  } finally {
    app.launching = false;
  }
}

export async function stop() {
  await api.stop();
}

export function canRun() {
  return !!app.project && (app.project.info.run_modes.length ?? 0) > 0;
}

/** Stop applies only to processes Fennec started (and the debug session). */
export function canStop() {
  return app.build.running || app.run.running || debugging();
}

/** A debug session exists (module `debug`). */
export function debugging() {
  return app.debugPhase !== "none";
}

/** Debug: the module is on, the project is Unreal, and nothing runs. */
export function canDebug() {
  return (
    app.project?.info.provider === "unreal" &&
    moduleEnabled("debug") &&
    !app.launching &&
    !app.build.running &&
    !app.run.running &&
    !debugging()
  );
}

/** "Attach to process…": the module is on, the project is Unreal, no session exists. */
export function canAttach() {
  return app.project?.info.provider === "unreal" && moduleEnabled("debug") && !app.launching && !debugging();
}

/** Opens the "Attach to process…" picker. */
export function openAttachPicker() {
  if (canAttach()) openModal({ kind: "attach" });
}

/** Runs `f` from the module `debug`'s code (loaded on first use). */
function withDebug(f: (m: typeof import("./debug.svelte")) => unknown) {
  void import("./debug.svelte").then(f).catch(showError);
}

/** Execution control of a debug session (module `debug`). */
export const debugControl = {
  continue: () => withDebug((m) => m.debugContinue()),
  pause: () => withDebug((m) => m.debugPause()),
  stepOver: () => withDebug((m) => m.debugStep("over")),
  stepInto: () => withDebug((m) => m.debugStep("into")),
  stepOut: () => withDebug((m) => m.debugStep("out")),
};

/** Debug (Alt+F5), from the module's code (loaded on first use). */
export function debugPlay() {
  if (!canDebug()) return;
  void import("./debug.svelte").then((m) => m.debugPlay()).catch(showError);
}

// ------------------------------------------------------------- sidebar

export function toggleSidebar() {
  app.layout.sidebarVisible = !app.layout.sidebarVisible;
}

/** Palette "Ask the project...": the Search view in Semantic mode, its query focused. */
export async function askProject() {
  app.layout.searchMode = "semantic";
  await findInFiles();
}

/** Shows the Search view and focuses its query. */
export async function findInFiles() {
  app.layout.sidebarVisible = true;
  app.layout.sidebarView = "search";
  const m = await import("./search.svelte");
  m.focusSearch();
}

/** Loads the tree code on first use, like the sidebar. */
async function revealActiveFile() {
  const m = await import("./files.svelte");
  await m.revealActiveFile();
}

// ------------------------------------------------------------- unreal

/** Live Coding needs a running editor; its shortcut says so instead of doing nothing. */
export function liveCoding() {
  if (!app.editor.running) {
    toast({ severity: "info", title: t("unreal.liveCodingNoEditor"), message: "" });
    return;
  }
  // A second request would be ignored by the editor anyway.
  if (app.liveCoding) return;
  void api.unreal.liveCoding().catch(showError);
}

export async function enableRemoteInProject() {
  const yes = await ask(t("unreal.enableRemote.body"), { title: t("unreal.enableRemote.title") });
  if (!yes) return;
  try {
    await api.unreal.enableRemote();
    app.remoteEnabledInProject = true;
  } catch (e) {
    showError(e);
  }
}

// ------------------------------------------------------------- registry

export interface Command {
  id: string;
  label: string;
  run: () => unknown;
  enabled?: () => boolean;
}

export function commands(): Command[] {
  const hasProject = () => !!app.project;
  const unreal = () => app.project?.info.provider === "unreal";
  const hasTab = () => app.viewerTabs.active != null;
  const hasFolder = () => !!app.project || !!app.plainRoot;
  return [
    { id: "play", label: t("action.play"), run: () => play(true), enabled: canRun },
    { id: "run_without_build", label: t("action.run_without_build"), run: () => play(false), enabled: canRun },
    { id: "stop", label: app.debugAttached ? t("action.detach") : t("action.stop"), run: stop, enabled: canStop },
    { id: "debug", label: t("action.debug"), run: debugPlay, enabled: canDebug },
    { id: "debug_attach", label: t("action.debug_attach"), run: openAttachPicker, enabled: canAttach },
    { id: "build", label: t("action.build"), run: () => build({ kind: "build" }), enabled: hasProject },
    { id: "rebuild", label: t("action.rebuild"), run: () => build({ kind: "rebuild" }), enabled: hasProject },
    { id: "clean", label: t("action.clean"), run: () => build({ kind: "clean" }), enabled: hasProject },
    { id: "open_project", label: t("action.open_project"), run: openFolderDialog },
    { id: "new_window", label: t("action.new_window"), run: () => api.openInNewWindow("") },
    { id: "toggle_problems", label: t("action.toggle_problems"), run: () => (app.tab = "problems") },
    { id: "next_problem", label: t("action.next_problem"), run: () => stepSelectedProblem(1), enabled: hasProject },
    { id: "previous_problem", label: t("action.previous_problem"), run: () => stepSelectedProblem(-1), enabled: hasProject },
    { id: "close_tab", label: t("action.close_tab"), run: () => closeViewerTab(), enabled: hasTab },
    { id: "previous_tab", label: t("action.previous_tab"), run: previousViewerTab, enabled: () => app.viewerTabs.tabs.length > 1 },
    { id: "navigate_back", label: t("action.navigate_back"), run: navigateBack, enabled: canNavigateBack },
    { id: "navigate_forward", label: t("action.navigate_forward"), run: navigateForward, enabled: canNavigateForward },
    { id: "toggle_sidebar", label: t("action.toggle_sidebar"), run: toggleSidebar, enabled: hasFolder },
    { id: "quick_open", label: t("action.quick_open"), run: () => openModal({ kind: "quickOpen" }), enabled: hasFolder },
    { id: "find_in_files", label: t("action.find_in_files"), run: findInFiles, enabled: hasFolder },
    {
      id: "go_to_definition",
      label: t("action.go_to_definition"),
      run: () => import("./codeNav").then((m) => m.goToDefinitionAtCursor()).catch(showError),
      enabled: () => app.index != null && hasTab(),
    },
    {
      id: "toggle_header_source",
      label: t("action.toggle_header_source"),
      run: () => import("./codeNav").then((m) => m.toggleHeaderSource()).catch(showError),
      enabled: hasTab,
    },
    {
      id: "who_includes",
      label: t("action.who_includes"),
      run: () => import("./codeNav").then((m) => m.whoIncludes()).catch(showError),
      enabled: () => app.index != null && hasTab(),
    },
    { id: "go_to_symbol", label: t("action.go_to_symbol"), run: () => openModal({ kind: "symbolSearch" }), enabled: () => app.index != null },
    { id: "file_outline", label: t("action.file_outline"), run: () => openModal({ kind: "outline" }), enabled: () => app.index != null && hasTab() },
    { id: "rebuild_index", label: t("action.rebuild_index"), run: () => api.indexRebuild().catch(showError), enabled: () => app.index != null },
    {
      id: "prepare_semantic",
      label: t("action.prepare_semantic"),
      run: () => api.semanticPrepare().catch(showError),
      enabled: () => app.semantic != null && ["notPrepared", "failed", "ready"].includes(app.semantic.state),
    },
    {
      id: "rebuild_semantic",
      label: t("action.rebuild_semantic"),
      run: () => api.semanticRebuild().catch(showError),
      enabled: () => app.semantic != null,
    },
    {
      id: "cancel_semantic",
      label: t("action.cancel_semantic"),
      run: () => api.semanticCancel().catch(showError),
      enabled: () => app.semantic != null && ["waiting", "running", "paused", "needsModel"].includes(app.semantic.state),
    },
    // Ctrl+Alt+E explains the selection or the symbol; the others have no default key.
    { id: "explain_symbol", label: t("action.explain_symbol"), run: explainSymbolAtCursor, enabled: canExplainSymbol },
    { id: "explain_file", label: t("action.explain_file"), run: explainActiveFile, enabled: canExplainFile },
    { id: "explain_error", label: t("action.explain_error"), run: explainSelectedProblem, enabled: canExplainProblem },
    { id: "ask_project", label: t("action.ask_project"), run: () => void askProject(), enabled: canAskProject },
    // Module `debug`: loaded on first use if the module is on.
    {
      id: "toggle_breakpoint",
      label: t("action.toggle_breakpoint"),
      run: () => import("./debug.svelte").then((m) => m.toggleBreakpointAtCursor()).catch(showError),
      enabled: () => unreal() && moduleEnabled("debug") && hasTab(),
    },
    {
      id: "remove_all_breakpoints",
      label: t("action.remove_all_breakpoints"),
      run: () => import("./debug.svelte").then((m) => m.removeAllBreakpoints()).catch(showError),
      enabled: () => unreal() && moduleEnabled("debug"),
    },
    { id: "debug_continue", label: t("action.debug_continue"), run: debugControl.continue, enabled: () => app.debugPhase === "paused" },
    { id: "debug_pause", label: t("action.debug_pause"), run: debugControl.pause, enabled: () => app.debugPhase === "running" },
    { id: "debug_step_over", label: t("action.debug_step_over"), run: debugControl.stepOver, enabled: () => app.debugPhase === "paused" },
    { id: "debug_step_into", label: t("action.debug_step_into"), run: debugControl.stepInto, enabled: () => app.debugPhase === "paused" },
    { id: "debug_step_out", label: t("action.debug_step_out"), run: debugControl.stepOut, enabled: () => app.debugPhase === "paused" },
    { id: "debug_panel", label: t("action.debug_panel"), run: () => withDebug((m) => m.toggleDebugPanel()), enabled: () => debugging() },
    { id: "reveal_active_file", label: t("action.reveal_active_file"), run: revealActiveFile, enabled: hasTab },
    { id: "pin_tab", label: t("action.pin_tab"), run: () => toggleViewerPin(), enabled: hasTab },
    { id: "settings", label: t("action.settings"), run: () => openModal({ kind: "settings" }) },
    { id: "open_logs_folder", label: t("action.open_logs_folder"), run: () => api.openLogsFolder().catch(showError) },
    { id: "check_updates", label: t("update.check"), run: checkForUpdates },
    { id: "command_palette", label: t("action.command_palette"), run: () => openModal({ kind: "palette" }) },
    { id: "select_configuration", label: t("action.select_configuration"), run: () => (app.selectionOpen = true), enabled: () => !!app.selection },
    { id: "unreal_live_coding", label: t("unreal.liveCoding"), run: liveCoding, enabled: unreal },
    { id: "unreal_focus_editor", label: t("unreal.focusEditor"), run: () => api.unreal.focusEditor(), enabled: unreal },
    { id: "unreal_regenerate", label: t("unreal.regenerate"), run: () => api.unreal.regenerate().catch(showError), enabled: unreal },
    { id: "unreal_deep_clean", label: t("unreal.deepClean"), run: () => openModal({ kind: "clean", busy: false }), enabled: unreal },
  ];
}

export function runCommand(id: string) {
  const c = commands().find((c) => c.id === id);
  if (c && (!c.enabled || c.enabled())) void c.run();
}
