// User actions, shared by the toolbar, keyboard shortcuts and the palette.
import { ask, open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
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
  explanationsOn,
  toggleAiPanel,
} from "./explain.svelte";
import { checkForUpdates } from "./update.svelte";
import { RULES, type ActionState } from "./enabled";
import { pushRecent } from "./palette";
import { closeEffects, type CloseEffect, type CloseState } from "./closeProject";
import { parentsToList, planDrop, PROJECT_EXTENSIONS } from "./drop";
import { toAbsolute } from "./fileTree";
import type { TreeEntry } from "./bindings/TreeEntry";
import { pathKey } from "./viewerTabs";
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
  toggleBottomPanel,
  toggleProblems,
  toggleViewerPin,
  openModal,
  projectRoot,
  closeModal,
} from "./state.svelte";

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

/**
 * Paths dropped on the window. With no project (or folder) open, the first
 * one opens here. Else the files of the open folder show in the viewer, one
 * tab each, and the first other path (a folder, a project file, a path
 * outside) opens a new window.
 */
export async function openDropped(paths: string[]) {
  const root = projectRoot();
  if (!root) {
    if (paths.length) await openPath(paths[0]);
    return;
  }
  try {
    const files = await filesAmong(root, paths);
    const plan = planDrop(root, paths, (p) => files.has(pathKey(p)));
    for (const f of plan.files) navigate(f);
    if (plan.window) await api.openInNewWindow(plan.window);
  } catch (e) {
    showError(e);
  }
}

/**
 * Which of `paths` are files of the open folder (by `pathKey`), read from
 * their folders' listings. A path missing from its listing (or whose folder
 * cannot be listed) is not counted: it keeps the new window.
 */
async function filesAmong(root: string, paths: string[]): Promise<Set<string>> {
  const files = new Set<string>();
  await Promise.all(
    parentsToList(root, paths).map(async (dir) => {
      const entries = await api.listFolder(dir).catch((): TreeEntry[] => []);
      for (const e of entries) if (!e.isDir) files.add(pathKey(toAbsolute(root, dir ? `${dir}/${e.name}` : e.name)));
    }),
  );
  return files;
}

/** Files asked for while the project to open is being chosen. */
let waiting: FileGoto[] = [];

/** `fennec <file>:<line>`, the Unreal editor: shows the files this window was asked for. */
export async function showAskedFiles() {
  waiting.push(...(await api.takeGotos()));
  if (!app.project && !app.plainRoot) return;
  // The first one last: it is the tab shown.
  for (const g of waiting.splice(0).reverse()) navigate(g.path, g.line, g.column);
}

export async function openCandidate(c: Candidate, folder: string | null) {
  try {
    closeModal("projectPicker");
    applyOpened(await api.openProject(c.file, c.provider, folder));
    if (waiting.length) await showAskedFiles();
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

const SETTINGS_FILTERS = [{ name: "TOML", extensions: ["toml"] }];

/** "Export settings…": a file to send to someone else or keep. */
export async function exportSettings() {
  try {
    const path = await saveDialog({ defaultPath: "fennec-settings.toml", filters: SETTINGS_FILTERS });
    if (!path) return;
    await api.exportSettings(path);
    toast({ severity: "info", title: t("settings.exported"), message: path });
  } catch (e) {
    showError(e);
  }
}

/** "Import settings…": asks first, showing the commands the file brings. */
export async function importSettings() {
  try {
    const path = await openDialog({ filters: SETTINGS_FILTERS });
    if (typeof path !== "string") return;
    const commands = await api.importSettingsCommands(path);
    const body = [t("ask.importSettings.body", { path })];
    if (commands.length) body.push(t("ask.importSettings.commands", { commands: commands.join("\n") }));
    const yes = await ask(body.join("\n\n"), {
      title: t("ask.importSettings.title"),
      kind: commands.length ? "warning" : "info",
      okLabel: t("ask.importSettings.yes"),
      cancelLabel: t("ask.importSettings.no"),
    });
    if (!yes) return;
    const backup = await api.importSettings(path);
    toast({ severity: "info", title: t("settings.imported"), message: backup ? t("settings.importBackup", { path: backup }) : "" });
  } catch (e) {
    showError(e);
  }
}

/** Plain folder mode: pick the project file to open in this window instead. */
export async function pickProjectFileForPlainFolder() {
  const root = app.plainRoot;
  const file = await openDialog({ defaultPath: root ?? undefined, filters: [{ name: "Projects", extensions: PROJECT_EXTENSIONS }] });
  if (typeof file !== "string") return;
  resetProject();
  await openPath(file);
}

/** The state `closeEffects` reads. */
function closeState(): CloseState {
  return {
    building: app.build.running,
    running: app.run.running,
    launching: app.launching,
    debugPhase: app.debugPhase,
    debugAttached: app.debugAttached,
  };
}

/** What closing the project now would stop (the confirmation's list). */
export function projectCloseEffects(): CloseEffect[] {
  return closeEffects(closeState());
}

/** Toolbar and palette "Close project": asks first when something would stop, else closes at once. */
export function requestCloseProject() {
  if (projectCloseEffects().length > 0) openModal({ kind: "closeProject" });
  else void closeProject();
}

export async function closeProject() {
  closeModal("closeProject");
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

/** A debug session exists (module `debug`). */
export function debugging() {
  return app.debugPhase !== "none";
}

/** Opens the "Attach to process…" picker. */
export function openAttachPicker() {
  if (isEnabled("debug_attach")) openModal({ kind: "attach" });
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
  if (!isEnabled("debug")) return;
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

/**
 * An action of the toolbar, the menus, the shortcuts and the palette.
 * `enabled` says whether it is possible now (absent: always); `reason`, when
 * it is not, a translation key (`reason.*`) that says why, shown in the
 * disabled control's tooltip and on the palette's row. Both come from `RULES`
 * (`enabled.ts`) for the build / run / debug / Unreal actions; the others
 * name their reason with `why` (else `reason.unavailable`).
 */
export interface Command {
  id: string;
  label: string;
  run: () => unknown;
  enabled?: () => boolean;
  reason?: () => string | null;
  /** The reason key of a registry command whose `enabled` is false. */
  why?: string;
}

/** The app state the rules of `enabled.ts` read. */
export function actionState(): ActionState {
  const project = app.project;
  return {
    hasProject: !!project,
    unreal: project?.info.provider === "unreal",
    hasRunModes: (project?.info.run_modes.length ?? 0) > 0,
    building: app.build.running,
    running: app.run.running,
    launching: app.launching,
    editorRunning: app.editor.running,
    liveCoding: app.liveCoding,
    debugModule: moduleEnabled("debug"),
    debugPhase: app.debugPhase,
  };
}

/** Whether the action `id` is possible now: what every control and shortcut reads. */
export function isEnabled(id: string): boolean {
  const rule = RULES[id];
  if (rule) return rule(actionState()) == null;
  const c = commands().find((c) => c.id === id);
  return !!c && (!c.enabled || c.enabled());
}

/** Why the action `id` is not possible now, translated; `null` when it is. */
export function disabledReason(id: string): string | null {
  const c = commands().find((c) => c.id === id);
  const key = c?.reason?.();
  return key ? t(key) : null;
}

/** `label`, followed by why the action `id` is disabled if it is: a tooltip. */
export function actionTitle(id: string, label: string): string {
  const why = disabledReason(id);
  return why ? `${label} — ${why}` : label;
}

export function commands(): Command[] {
  return registry().map((c) => {
    const rule = RULES[c.id];
    if (rule) {
      const reason = () => rule(actionState());
      return { ...c, enabled: () => reason() == null, reason };
    }
    const enabled = c.enabled;
    if (!enabled) return c;
    return { ...c, reason: () => (enabled() ? null : (c.why ?? "reason.unavailable")) };
  });
}

/** Every command; `commands()` adds the rules of `enabled.ts`. */
function registry(): Command[] {
  const hasProject = () => !!app.project;
  const unreal = () => app.project?.info.provider === "unreal";
  const hasTab = () => app.viewerTabs.active != null;
  const hasFolder = () => !!app.project || !!app.plainRoot;
  return [
    { id: "play", label: t("action.play"), run: () => play(true) },
    { id: "run_without_build", label: t("action.run_without_build"), run: () => play(false) },
    { id: "stop", label: app.debugAttached ? t("action.detach") : t("action.stop"), run: stop },
    { id: "debug", label: t("action.debug"), run: debugPlay },
    { id: "debug_attach", label: t("action.debug_attach"), run: openAttachPicker },
    { id: "build", label: t("action.build"), run: () => build({ kind: "build" }) },
    { id: "rebuild", label: t("action.rebuild"), run: () => build({ kind: "rebuild" }) },
    { id: "clean", label: t("action.clean"), run: () => build({ kind: "clean" }) },
    { id: "open_project", label: t("action.open_project"), run: openFolderDialog },
    { id: "close_project", label: t("action.close_project"), run: requestCloseProject, enabled: hasFolder, why: "reason.noFolder" },
    { id: "new_window", label: t("action.new_window"), run: () => api.openInNewWindow("") },
    { id: "toggle_problems", label: t("action.toggle_problems"), run: toggleProblems },
    { id: "toggle_bottom_panel", label: t("action.toggle_bottom_panel"), run: toggleBottomPanel, enabled: () => !!app.project, why: "reason.noProject" },
    { id: "toggle_ai_panel", label: t("action.toggle_ai_panel"), run: toggleAiPanel, enabled: explanationsOn, why: "reason.noExplanations" },
    { id: "next_problem", label: t("action.next_problem"), run: () => stepSelectedProblem(1), enabled: hasProject, why: "reason.noProject" },
    { id: "previous_problem", label: t("action.previous_problem"), run: () => stepSelectedProblem(-1), enabled: hasProject, why: "reason.noProject" },
    { id: "close_tab", label: t("action.close_tab"), run: () => closeViewerTab(), enabled: hasTab, why: "reason.noFile" },
    { id: "previous_tab", label: t("action.previous_tab"), run: previousViewerTab, enabled: () => app.viewerTabs.tabs.length > 1, why: "reason.oneTab" },
    { id: "navigate_back", label: t("action.navigate_back"), run: navigateBack, enabled: canNavigateBack },
    { id: "navigate_forward", label: t("action.navigate_forward"), run: navigateForward, enabled: canNavigateForward },
    { id: "toggle_sidebar", label: t("action.toggle_sidebar"), run: toggleSidebar, enabled: hasFolder, why: "reason.noFolder" },
    { id: "quick_open", label: t("action.quick_open"), run: () => openModal({ kind: "quickOpen" }), enabled: hasFolder, why: "reason.noFolder" },
    { id: "find_in_files", label: t("action.find_in_files"), run: findInFiles, enabled: hasFolder, why: "reason.noFolder" },
    {
      id: "go_to_definition",
      label: t("action.go_to_definition"),
      run: () => import("./codeNav").then((m) => m.goToDefinitionAtCursor()).catch(showError),
      enabled: () => app.index != null && hasTab(),
    },
    {
      id: "find_usages",
      label: t("action.find_usages"),
      run: () => import("./codeNav").then((m) => m.findUsagesAtCursor()).catch(showError),
      enabled: hasTab,
      why: "reason.noFile",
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
    { id: "go_to_symbol", label: t("action.go_to_symbol"), run: () => openModal({ kind: "symbolSearch" }), enabled: () => app.index != null, why: "reason.noIndex" },
    { id: "file_outline", label: t("action.file_outline"), run: () => openModal({ kind: "outline" }), enabled: () => app.index != null && hasTab() },
    { id: "rebuild_index", label: t("action.rebuild_index"), run: () => api.indexRebuild().catch(showError), enabled: () => app.index != null, why: "reason.noIndex" },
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
    { id: "debug_continue", label: t("action.debug_continue"), run: debugControl.continue },
    { id: "debug_pause", label: t("action.debug_pause"), run: debugControl.pause },
    { id: "debug_step_over", label: t("action.debug_step_over"), run: debugControl.stepOver },
    { id: "debug_step_into", label: t("action.debug_step_into"), run: debugControl.stepInto },
    { id: "debug_step_out", label: t("action.debug_step_out"), run: debugControl.stepOut },
    { id: "debug_panel", label: t("action.debug_panel"), run: () => withDebug((m) => m.toggleDebugPanel()), enabled: () => debugging(), why: "reason.noDebugSession" },
    { id: "reveal_active_file", label: t("action.reveal_active_file"), run: revealActiveFile, enabled: hasTab, why: "reason.noFile" },
    { id: "pin_tab", label: t("action.pin_tab"), run: () => toggleViewerPin(), enabled: hasTab, why: "reason.noFile" },
    { id: "settings", label: t("action.settings"), run: () => openModal({ kind: "settings" }) },
    { id: "export_settings", label: t("action.export_settings"), run: exportSettings },
    { id: "import_settings", label: t("action.import_settings"), run: importSettings },
    { id: "open_logs_folder", label: t("action.open_logs_folder"), run: () => api.openLogsFolder().catch(showError) },
    { id: "check_updates", label: t("update.check"), run: checkForUpdates },
    { id: "command_palette", label: t("action.command_palette"), run: () => openModal({ kind: "palette" }) },
    { id: "select_configuration", label: t("action.select_configuration"), run: () => (app.selectionOpen = true), enabled: () => !!app.selection, why: "reason.noProject" },
    { id: "unreal_live_coding", label: t("unreal.liveCoding"), run: liveCoding },
    { id: "unreal_focus_editor", label: t("unreal.focusEditor"), run: () => api.unreal.focusEditor() },
    { id: "unreal_regenerate", label: t("unreal.regenerate"), run: () => api.unreal.regenerate().catch(showError) },
    { id: "unreal_deep_clean", label: t("unreal.deepClean"), run: () => openModal({ kind: "clean", busy: false }) },
  ];
}

/** Runs the action `id`; a disabled one does nothing (a shortcut on it included). Whether it ran. */
export function runCommand(id: string): boolean {
  const c = commands().find((c) => c.id === id);
  if (!c || (c.enabled && !c.enabled())) return false;
  void c.run();
  return true;
}

/** Remembers `id` as run from the palette or a shortcut (the palette's recent list). */
export function rememberCommand(id: string) {
  app.recentCommands = pushRecent(app.recentCommands, id);
}
