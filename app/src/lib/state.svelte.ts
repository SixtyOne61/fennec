// Window-wide state and the handling of events pushed by the backend.
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { SvelteMap } from "svelte/reactivity";
import { LineBuffer } from "./console";
import { errorMessage, t } from "./i18n.svelte";
import type { SearchMode } from "./semanticView";
import { DEFAULT_AI_PANEL_WIDTH, DEFAULT_DEBUG_PANEL_WIDTH, DEFAULT_HIDDEN_LEVELS, DEFAULT_SIDEBAR_WIDTH, DEFAULT_SPLIT, sanitizeLayout, toSaved, type SidebarView } from "./layout";
import { autoSwitch, defaultTab, tabOnBuildEnd, tabOnStart, tabsFor, toggleProblemsTab, type Tab } from "./tabs";
import { addToHistory, admitToast, ToastTimers, type ToastHold } from "./toasts";
import { EMPTY_HISTORY, back, current, forward, push, type Location, type NavHistory } from "./navHistory";
import {
  EMPTY_TABS,
  activateTab,
  closeAllTabs,
  closeOtherTabs,
  closeTab,
  closeTabsToRight,
  activeTab,
  openTab,
  pathKey,
  previousTab,
  restoreTabs,
  togglePin,
  toSavedTabs,
  type ViewerTabs,
} from "./viewerTabs";
import { filterForCounter, stepProblem, toProblemFilter, visibleOrder, widenToReveal, type StoredProblemFilter } from "./problems";
import type { ModalKind } from "./overlays";
import {
  api,
  type AiInstallStatus,
  type AiRuntimeState,
  type Bootstrap,
  type Candidate,
  type DebugPhase,
  type IndexStatus,
  type IndexSymbol,
  type SemanticStatus,
  type Layout,
  type ModuleView,
  type OpenedProject,
  type Pane,
  type Problem,
  type ProblemSource,
  type RecentProject,
  type RunMode,
  type Selection,
  type Settings,
  type Severity,
  type UiEvent,
} from "./ipc";

export type { Tab };

export interface Toast {
  id: number;
  severity: Severity | "info";
  title: string;
  message: string;
  problemId?: number | null;
  action?: { label: string; run: () => void };
  sticky?: boolean;
  /** Milliseconds since the epoch, set by `toast()`. */
  at?: number;
}

/** One row of the location picker: a file of the project, at a line if given. */
export interface LocationItem {
  /** Relative to the project root. */
  path: string;
  line: number | null;
  /** Shown after the path (the include line...). */
  detail: string;
}

/**
 * The open modal; there is at most one, so opening one replaces the one
 * before it. Change it through `openModal` and `closeModal`.
 */
export type Modal = (
  | { kind: "palette" | "quickOpen" | "symbolSearch" | "outline" | "settings" | "attach" }
  /** "Close project?" while a build, a run or a debug session would stop (`closeEffects`). */
  | { kind: "closeProject" }
  /** Unreal Deep Clean; `busy` while the clean runs (it cannot close then). */
  | { kind: "clean"; busy: boolean }
  /** Several projects in the opened folder: the one to open. */
  | { kind: "projectPicker"; candidates: Candidate[]; folder: string }
  /** Go to definition could not choose: the candidates to pick from. */
  | { kind: "definitionPicker"; name: string; candidates: IndexSymbol[] }
  /** Places to pick from (who includes this file, header/source). */
  | { kind: "locationPicker"; label: string; items: LocationItem[] }
) & { kind: ModalKind };

export const app = $state({
  ready: false,
  version: "",
  platform: "",
  settings: null as Settings | null,
  keybindings: {} as Record<string, string>,
  /** The shipped keybindings (Settings' "Reset"). */
  defaultKeybindings: {} as Record<string, string>,
  /** Commands last run from the palette or a shortcut, most recent first (this window, not saved). */
  recentCommands: [] as string[],
  modules: [] as ModuleView[],
  recent: [] as RecentProject[],
  contextMenu: false,

  project: null as OpenedProject | null,
  plainRoot: null as string | null,
  selection: null as Selection | null,
  runMode: null as RunMode | null,
  launchArgs: "",
  mutedCategories: [] as string[],
  remoteEnabledInProject: false,
  /** Symbol index of the open project; null when the `index` module is off. */
  index: null as IndexStatus | null,
  /** Semantic search vectors of the open project; null when off. */
  semantic: null as SemanticStatus | null,
  /** Downloads of the `ai` module; null until `lib/ai.svelte` is loaded (module on). */
  aiInstall: null as AiInstallStatus | null,
  /** Last state of the embedding server; null until it is first used. */
  aiRuntime: null as AiRuntimeState | null,
  /** Last state of the explanation server (the AI panel's model); null until it is first used. */
  llmRuntime: null as AiRuntimeState | null,

  build: { running: false, label: "" },
  run: { running: false },
  /** Play was clicked and its command has not answered yet. */
  launching: false,
  editor: { running: false, external: false, connected: false, discoveryError: null as string | null },
  /** A Live Coding compile runs in the editor (whoever started it). */
  liveCoding: false,
  /** Phase of the debug session (module `debug`); its details live in `lib/debug.svelte`. */
  debugPhase: "none" as DebugPhase,
  /** The debug session is attached to a process: Stop is Detach. */
  debugAttached: false,

  tab: "build" as Tab,
  /** Layout remembered per project (with `tab`), see `persistLayout`. */
  layout: {
    viewerSplit: DEFAULT_SPLIT,
    /** The bottom panel shows only its tab bar (Ctrl+J, double-click on the divider). */
    bottomCollapsed: false,
    hiddenLevels: {
      build: [...DEFAULT_HIDDEN_LEVELS],
      run: [...DEFAULT_HIDDEN_LEVELS],
      editor: [...DEFAULT_HIDDEN_LEVELS],
      debug: [...DEFAULT_HIDDEN_LEVELS],
    } as Record<Pane, string[]>,
    groupProblemsByFile: false,
    sidebarVisible: true,
    sidebarWidth: DEFAULT_SIDEBAR_WIDTH,
    sidebarView: "files" as SidebarView,
    /** Expanded tree folders as saved; kept in sync by `files.svelte.ts`. */
    expandedFolders: [] as string[],
    /** Search view mode; Semantic applies only while semantic search is on. */
    searchMode: "text" as SearchMode,
    /** The AI side panel; it shows only while the module and its explanations option are on. */
    aiPanelOpen: false,
    aiPanelWidth: DEFAULT_AI_PANEL_WIDTH,
    /** The Debug side panel (module `debug`); it shows only during a debug session. */
    debugPanelOpen: true,
    debugPanelWidth: DEFAULT_DEBUG_PANEL_WIDTH,
    debugEngineFrames: true,
  },
  /** Tabs with activity the user has not seen (a process started there). */
  activity: {} as Partial<Record<Tab, boolean>>,
  /** Problems panel filter; shared with the F8 / Shift+F8 actions. */
  problemsFilter: { source: "all" as ProblemSource | "all", hidden: [] as Severity[], text: "" },
  /** The user's filter before a reveal widened it, for "Restore filter"; in memory only. */
  problemsFilterBefore: null as StoredProblemFilter | null,
  /** Selected problem in the Problems panel. */
  selectedProblem: null as number | null,
  /** Bumped to make the Problems panel reveal a problem. */
  reveal: { id: 0, nonce: 0 },
  /** Files open in the viewer; no tab, no viewer. Change it through `navigate` and the helpers below. */
  viewerTabs: EMPTY_TABS as ViewerTabs,
  /** Bumped by `navigate`: the viewer moves to the active tab's line. */
  viewerJump: 0,
  /** Back / Forward history of the window, in memory only. Changed by `navigate`, `navigateBack` and `navigateForward`. */
  navHistory: EMPTY_HISTORY as NavHistory,
  /** The open modal (palette, Go to file, a picker, Settings…), see `Modal`. */
  modal: null as Modal | null,
  /** Build selection popover in the toolbar. */
  selectionOpen: false,
  toasts: [] as Toast[],
  /** Toasts dropped or dismissed this session, newest first (memory only). */
  toastHistory: [] as Toast[],
  toastHistoryUnread: 0,
  /** The toast history popover is open: toasts on screen are hidden and paused. */
  toastHistoryOpen: false,
  focused: true,
  /** Version counters of the console buffers, read by components. */
  consoleVersion: { build: 0, run: 0, editor: 0, debug: 0 } as Record<Pane, number>,
});

const PANES: readonly Pane[] = ["build", "run", "editor", "debug"];

export const consoles: Record<Pane, LineBuffer> = {
  build: new LineBuffer(),
  run: new LineBuffer(),
  editor: new LineBuffer(),
  debug: new LineBuffer(),
};

export const problems = new SvelteMap<number, Problem>();

let toastSeq = 0;
const toastTimers = new ToastTimers((id) => dismissToast(id));

function recordToasts(items: Toast[]) {
  if (items.length === 0) return;
  app.toastHistory = addToHistory(app.toastHistory, items);
  app.toastHistoryUnread = Math.min(app.toastHistory.length, app.toastHistoryUnread + items.length);
}

function removeToast(id: number) {
  toastTimers.cancel(id);
  app.toasts = app.toasts.filter((t) => t.id !== id);
}

/**
 * Shows a toast. An identical toast already on screen is replaced (moved to
 * the top, timer restarted) instead of stacking copies of the same message.
 * While the history is open it goes straight there.
 */
export function toast(x: Omit<Toast, "id">) {
  const id = ++toastSeq;
  const { shown, removed, toHistory } = admitToast(app.toasts, { ...x, id, at: Date.now() }, app.toastHistoryOpen);
  for (const r of removed) toastTimers.cancel(r.id);
  app.toasts = shown;
  recordToasts(toHistory);
  if (!x.sticky && shown.some((o) => o.id === id)) toastTimers.start(id);
}

/** Pauses (`on`) or resumes the countdown of a toast: the pointer is over it, or the focus in it. */
export function holdToast(id: number, reason: Exclude<ToastHold, "history">, on: boolean) {
  if (on) toastTimers.hold(id, reason);
  else toastTimers.release(id, reason);
}

/** Opens or closes the toast history: while open, toasts on screen are hidden and paused. */
export function setToastHistoryOpen(open: boolean) {
  if (app.toastHistoryOpen === open) return;
  app.toastHistoryOpen = open;
  if (open) toastTimers.holdAll("history");
  else toastTimers.releaseAll("history");
}

/** Removes a toast from the screen; it stays in the session history. */
export function dismissToast(id: number) {
  const x = app.toasts.find((t) => t.id === id);
  removeToast(id);
  if (x) recordToasts([x]);
}

export function markToastHistoryRead() {
  app.toastHistoryUnread = 0;
}

export function clearToastHistory() {
  app.toastHistory = [];
  app.toastHistoryUnread = 0;
}

export function showError(e: unknown) {
  toast({ severity: "error", title: t("error.generic"), message: errorMessage(e) });
}

/** Tab shown right after the current build started (see `tabOnBuildEnd`). */
let tabAtBuildStart: Tab | null = null;

/** The last console tab shown (not Problems): where "Toggle problems" goes back to. */
let lastConsoleTab: Tab | null = null;

/** Called with each bottom tab shown (BottomPanel). */
export function noteTabShown(tab: Tab) {
  if (tab !== "problems") lastConsoleTab = tab;
}

/**
 * "Toggle problems" (Ctrl+Shift+M): shows Problems, or goes back to the tab
 * shown before it. A collapsed panel opens on Problems.
 */
export function toggleProblems() {
  if (app.layout.bottomCollapsed) return showTab("problems");
  noteTabShown(app.tab);
  showTab(toggleProblemsTab(app.tab, lastConsoleTab, tabsFor(app.project?.info.provider, moduleEnabled("debug"))));
}

/** The user asked for `tab` (a click on it, a counter, a reveal): shown, the panel opened. */
export function showTab(tab: Tab) {
  app.tab = tab;
  app.layout.bottomCollapsed = false;
}

/**
 * An automatic switch to `next` (`null`: stay): a collapsed bottom panel
 * opens again only when the tab changes.
 */
export function switchTabAuto(next: Tab | null) {
  const r = autoSwitch(app.tab, next, app.layout.bottomCollapsed);
  app.tab = r.tab;
  app.layout.bottomCollapsed = r.collapsed;
}

/** Ctrl+J, a double-click on the divider: collapses the bottom panel to its tab bar, or opens it. */
export function toggleBottomPanel() {
  app.layout.bottomCollapsed = !app.layout.bottomCollapsed;
}

function onProcess(e: Extract<UiEvent, { type: "process" }>) {
  if (e.pane === "build") app.build = { running: e.running, label: e.label };
  else app.run = { running: e.running };
  if (e.running) {
    // The Unreal editor talks through its log, not its stdout.
    const editorRun = e.pane === "run" && app.project?.info.provider === "unreal" && app.runMode === "editor";
    const target: Tab = editorRun ? "editor" : e.pane;
    const next = tabOnStart(app.tab, target, problems.size);
    if (next) switchTabAuto(next);
    else app.activity[target] = true;
    if (e.pane === "build") tabAtBuildStart = app.tab;
  } else if (e.pane === "build" && tabAtBuildStart) {
    const failed = !e.killed && e.code !== null && e.code !== 0;
    switchTabAuto(tabOnBuildEnd(app.tab, tabAtBuildStart, failed));
    tabAtBuildStart = null;
  }
}

/** Problems in the order the panel shows them. */
export function problemOrder(): Problem[] {
  return visibleOrder(problems.values(), toProblemFilter(app.problemsFilter), app.layout.groupProblemsByFile);
}

/** Selects a problem and shows its location in the viewer, if it has one. */
export function selectProblem(p: Problem) {
  app.selectedProblem = p.id;
  const loc = p.diagnostic.location;
  if (loc) navigate(loc.file, loc.line, loc.column);
}

// ------------------------------------------------------------- viewer

/**
 * Shows a file in the viewer, at a line if given: switches to its tab or
 * opens one. Every way of opening a file goes through here (Problems,
 * console links...), so navigation history can hook this single entry point.
 */
export function navigate(path: string, line: number | null = null, column: number | null = null) {
  app.navHistory = push(app.navHistory, { path, line }, here());
  app.viewerTabs = openTab(app.viewerTabs, path, line, column);
  app.viewerJump++;
  // Ranked first by Go to file; ignored outside the project.
  void api.recordRecentFile(path).catch(() => {});
}

/**
 * Shows `line` of `path` like `navigate`, but adds to the back / forward
 * history only when it is another file than the one shown (a debug stop:
 * stepping in a file is not a navigation).
 */
export function revealLine(path: string, line: number) {
  const shown = app.viewerTabs.active;
  if (shown == null || pathKey(shown) !== pathKey(path)) {
    navigate(path, line);
    return;
  }
  app.viewerTabs = openTab(app.viewerTabs, path, line, null);
  app.viewerJump++;
}

/** Line shown by the viewer for its file, set by FileViewer while it is mounted. */
let viewerPosition: () => Location | null = () => null;

export function setViewerPosition(source: (() => Location | null) | null) {
  viewerPosition = source ?? (() => null);
}

/** What the viewer's cursor is on, set by FileViewer while it is mounted (F12 reads it). */
export interface ViewerCursor {
  path: string;
  /** The cursor's line, from 1. */
  line: number;
  /** Text of the cursor's line. */
  lineText: string;
  /** Cursor offset in `lineText`. */
  column: number;
  /** The whole lines selected (from 1); absent or `null` when nothing is. */
  selection?: { startLine: number; endLine: number } | null;
}

let viewerCursorSource: () => ViewerCursor | null = () => null;

export function setViewerCursor(source: (() => ViewerCursor | null) | null) {
  viewerCursorSource = source ?? (() => null);
}

export function viewerCursor(): ViewerCursor | null {
  return viewerCursorSource();
}

let viewerFindHandler: (() => boolean) | null = null;

/** The file viewer's find bar, opened by Ctrl+F when the code is not focused. */
export function setViewerFind(handler: (() => boolean) | null) {
  viewerFindHandler = handler;
}

/** Opens the viewer's find bar; false when no file is shown. */
export function openViewerFind(): boolean {
  return viewerFindHandler?.() ?? false;
}

/** Where the user is: the active tab, at the line the viewer shows if known. */
function here(): Location | null {
  const tab = activeTab(app.viewerTabs);
  if (!tab) return null;
  const pos = viewerPosition();
  const line = pos && pathKey(pos.path) === pathKey(tab.path) ? pos.line : tab.line;
  return { path: tab.path, line };
}

/** Shows a history entry without recording a navigation; reopens its tab if it was closed. */
function goTo(h: NavHistory) {
  if (h === app.navHistory) return;
  app.navHistory = h;
  const loc = current(h);
  if (!loc) return;
  app.viewerTabs = openTab(app.viewerTabs, loc.path, loc.line);
  app.viewerJump++;
}

export function canNavigateBack(): boolean {
  return back(app.navHistory, here()) !== app.navHistory;
}

export function canNavigateForward(): boolean {
  return forward(app.navHistory, here()) !== app.navHistory;
}

/** Alt+Left, mouse back button. */
export function navigateBack() {
  goTo(back(app.navHistory, here()));
}

/** Alt+Right, mouse forward button. */
export function navigateForward() {
  goTo(forward(app.navHistory, here()));
}

export function activateViewerTab(path: string) {
  app.viewerTabs = activateTab(app.viewerTabs, path);
}

/** Closes a viewer tab, the active one by default. */
export function closeViewerTab(path: string | null = app.viewerTabs.active) {
  if (path != null) app.viewerTabs = closeTab(app.viewerTabs, path);
}

/** Tab right-click menu: pinned tabs are never closed by these. */
export function closeOtherViewerTabs(path: string) {
  app.viewerTabs = closeOtherTabs(app.viewerTabs, path);
}

export function closeViewerTabsToRight(path: string) {
  app.viewerTabs = closeTabsToRight(app.viewerTabs, path);
}

export function closeAllViewerTabs() {
  app.viewerTabs = closeAllTabs(app.viewerTabs);
}

/** Ctrl+Tab: the previously used viewer tab. */
export function previousViewerTab() {
  app.viewerTabs = previousTab(app.viewerTabs);
}

export function toggleViewerPin(path: string | null = app.viewerTabs.active) {
  if (path != null) app.viewerTabs = togglePin(app.viewerTabs, path);
}

/** F8 / Shift+F8: next or previous problem, from anywhere in the workspace. */
export function stepSelectedProblem(dir: 1 | -1) {
  const p = stepProblem(problemOrder(), app.selectedProblem, dir);
  if (!p) return;
  selectProblem(p);
  // Without a location there is nothing to show in the viewer: show the row.
  if (!p.diagnostic.location) showTab("problems");
}

/**
 * Shows a problem in the Problems panel (toast "Show", console line). The
 * filter changes only if it hides the problem, and only as much as needed;
 * the user's filter is kept for "Restore filter".
 */
export function revealProblem(id: number) {
  const p = problems.get(id);
  const wider = p ? widenToReveal(app.problemsFilter, p) : null;
  if (wider) {
    // A second reveal keeps the filter the user chose, not the widened one.
    app.problemsFilterBefore ??= $state.snapshot(app.problemsFilter);
    app.problemsFilter = wider;
  }
  showTab("problems");
  app.reveal = { id, nonce: app.reveal.nonce + 1 };
}

/** A filter change by the user: it ends the "Restore filter" offer. */
export function setProblemsFilter(f: Partial<StoredProblemFilter>) {
  app.problemsFilter = { ...app.problemsFilter, ...f };
  app.problemsFilterBefore = null;
}

/** Status bar counters: Problems on one severity, every source, the text filter kept. */
export function showProblemsOf(severity: Severity) {
  setProblemsFilter(filterForCounter(app.problemsFilter, severity));
  showTab("problems");
}

/** Puts back the filter a reveal widened. */
export function restoreProblemsFilter() {
  if (!app.problemsFilterBefore) return;
  app.problemsFilter = app.problemsFilterBefore;
  app.problemsFilterBefore = null;
}

// ------------------------------------------------------------- alerts

let lastOsNotification = 0;

async function osNotify(severity: Severity, message: string) {
  const s = app.settings?.notifications;
  if (!s?.os || app.focused) return;
  const min = s.os_min_severity === "warning" ? 1 : 2;
  const rank = { info: 0, warning: 1, error: 2, crash: 3 }[severity];
  if (rank < min) return;
  const now = Date.now();
  // Crashes always notify; other problems at most every 5 s.
  if (severity !== "crash" && now - lastOsNotification < 5000) return;
  lastOsNotification = now;
  try {
    const n = await import("@tauri-apps/plugin-notification");
    let granted = await n.isPermissionGranted();
    if (!granted) granted = (await n.requestPermission()) === "granted";
    if (granted) {
      const title = severity === "crash" ? t("notify.crashTitle") : severity === "error" ? t("notify.errorTitle") : t("notify.warningTitle");
      n.sendNotification({ title, body: message.slice(0, 200) });
    }
    await getCurrentWindow().requestUserAttention(
      severity === "crash" ? UserAttentionType.Critical : UserAttentionType.Informational,
    );
  } catch (e) {
    console.warn("notification failed", e);
  }
}

function onAlert(e: Extract<UiEvent, { type: "alert" }>) {
  const s = app.settings?.notifications;
  if (e.severity === "crash" || (s?.toast && e.firstInSession)) {
    toast({
      severity: e.severity,
      title: e.severity === "crash" ? t("toast.crash") : t("toast.firstError"),
      message: e.message,
      problemId: e.problemId,
      sticky: e.severity === "crash",
      action: e.problemId != null ? { label: t("toast.show"), run: () => revealProblem(e.problemId!) } : undefined,
    });
  }
  void osNotify(e.severity, e.message);
}

function onNotice(e: Extract<UiEvent, { type: "notice" }>) {
  const actions: Record<string, { label: string; run: () => void }> = {
    focusEditor: { label: t("notice.focusEditor"), run: () => void api.unreal.focusEditor() },
    liveCoding: { label: t("notice.liveCoding"), run: () => void api.unreal.liveCoding() },
    debugAttach: { label: t("notice.debugAttach"), run: () => openModal({ kind: "attach" }) },
  };
  // Not a failure: the editor is only waiting in the debugger.
  const info = e.key === "notice.editorPausedInDebugger" || e.key === "notice.pluginInstalled";
  toast({
    severity: info ? "info" : "warning",
    title: t(e.key),
    message: e.detail ? errorMessage(e.detail) : "",
    action: e.action ? actions[e.action] : undefined,
  });
}

// ------------------------------------------------------------- events

export type FilesChanged = Extract<UiEvent, { type: "filesChanged" }>;
const filesListeners = new Set<(e: FilesChanged) => void>();

/**
 * Calls `f` with every `filesChanged` event of the open project (tree,
 * fuzzy search, text search...). Events flow once a feature listed files
 * (`api.listFolder`). Returns the unsubscribe function.
 */
export function onFilesChanged(f: (e: FilesChanged) => void): () => void {
  filesListeners.add(f);
  return () => filesListeners.delete(f);
}

export type DebugEvent = Extract<
  UiEvent,
  { type: "debugState" | "debugStopped" | "debugBreakpoints" | "debugEnded" | "debugSymbolsMissing" }
>;
const debugListeners = new Set<(e: DebugEvent) => void>();

/** Calls `f` with every debug event (module `debug`, see `debug.svelte.ts`). Returns the unsubscribe function. */
export function onDebugEvent(f: (e: DebugEvent) => void): () => void {
  debugListeners.add(f);
  return () => debugListeners.delete(f);
}

function onDebugState(e: Extract<UiEvent, { type: "debugState" }>) {
  const was = app.debugPhase;
  app.debugPhase = e.phase;
  app.debugAttached = e.phase !== "none" && e.attached;
  if (was === "none" && e.phase === "starting") {
    const next = tabOnStart(app.tab, "debug", problems.size);
    if (next) switchTabAuto(next);
    else app.activity.debug = true;
  }
}

export type SearchEvent = Extract<UiEvent, { type: "searchResults" | "searchDone" }>;
const searchListeners = new Set<(e: SearchEvent) => void>();

/** Calls `f` with every text search event (see `search.svelte.ts`). Returns the unsubscribe function. */
export function onSearchEvent(f: (e: SearchEvent) => void): () => void {
  searchListeners.add(f);
  return () => searchListeners.delete(f);
}

let projectGeneration = 0;

/** Changes each time a project or folder opens or closes: per-project caches compare it. */
export function currentProjectGeneration(): number {
  return projectGeneration;
}

/** Root folder of the open project or plain folder. */
export function projectRoot(): string | null {
  return app.project?.info.root ?? app.plainRoot;
}

export function handleBatch(events: UiEvent[]) {
  const touched = new Set<Pane>();
  for (const e of events) {
    switch (e.type) {
      case "lines":
        consoles[e.pane].push(e.lines);
        touched.add(e.pane);
        break;
      case "clearPane":
        consoles[e.pane].clear();
        touched.add(e.pane);
        break;
      case "problem":
        problems.set(e.problem.id, e.problem);
        break;
      case "problemsCleared":
        for (const [id, p] of problems) if (p.source === e.source) problems.delete(id);
        break;
      case "process":
        onProcess(e);
        break;
      case "editorSession":
        app.editor = { running: e.running, external: e.external, connected: e.connected, discoveryError: e.discoveryError };
        break;
      case "liveCoding":
        app.liveCoding = e.compiling;
        break;
      case "alert":
        onAlert(e);
        break;
      case "notice":
        onNotice(e);
        break;
      case "filesChanged":
        for (const f of filesListeners) f(e);
        break;
      case "searchResults":
      case "searchDone":
        for (const f of searchListeners) f(e);
        break;
      case "indexStatus":
        app.index = e.status;
        break;
      case "semanticStatus":
        app.semantic = e.status;
        break;
      case "debugState":
        onDebugState(e);
        for (const f of debugListeners) f(e);
        break;
      case "debugStopped":
      case "debugBreakpoints":
      case "debugEnded":
      case "debugSymbolsMissing":
        for (const f of debugListeners) f(e);
        break;
    }
  }
  for (const p of touched) app.consoleVersion[p] = consoles[p].version;
}

// ------------------------------------------------------------- boot

/** The settings part of the bootstrap, read again after an import. */
export function applySettings(b: Bootstrap) {
  app.settings = b.settings;
  app.keybindings = b.keybindings;
  app.defaultKeybindings = b.defaultKeybindings;
  app.modules = b.modules;
}

export function applyBootstrap(b: Bootstrap) {
  app.version = b.version;
  app.platform = b.platform;
  applySettings(b);
  app.recent = b.recent;
  app.contextMenu = b.contextMenu;
  app.ready = true;
}

export function applyOpened(o: OpenedProject) {
  app.project = o;
  app.plainRoot = null;
  app.selection = o.selection;
  app.runMode = o.runMode;
  app.launchArgs = o.launchArgs;
  app.mutedCategories = o.mutedCategories;
  app.remoteEnabledInProject = o.remoteEnabledInProject;
  applyLayout(o.layout, o.info.provider);
}

/** Plain folder mode: no build actions, but tree, viewer tabs and layout. */
export function applyPlainFolder(root: string, layout: Layout) {
  app.project = null;
  app.plainRoot = root;
  app.selection = null;
  app.runMode = null;
  app.launchArgs = "";
  app.mutedCategories = [];
  app.remoteEnabledInProject = false;
  applyLayout(layout, undefined);
}

function applyLayout(saved: Layout, provider: string | undefined) {
  projectGeneration++;
  const { tab, ...layout } = sanitizeLayout(saved, tabsFor(provider, moduleEnabled("debug")), defaultTab(provider));
  app.tab = tab;
  lastConsoleTab = null;
  app.layout = layout;
  app.viewerTabs = restoreTabs(saved.viewerTabs, saved.activeViewerTab);
  app.navHistory = EMPTY_HISTORY;
  lastSavedLayout = "";
  app.activity = {};
  app.selectedProblem = null;
  app.index = null;
  refreshSemantic();
  app.problemsFilter = { source: "all", hidden: [], text: "" };
  app.problemsFilterBefore = null;
  for (const c of Object.values(consoles)) c.clear();
  problems.clear();
  for (const p of PANES) app.consoleVersion[p] = consoles[p].version;
}

/** Reads the semantic search state once (its first event may come before
 * the window applied the project). Later changes come as events. */
function refreshSemantic() {
  const generation = projectGeneration;
  app.semantic = null;
  api
    .semanticStatus()
    .then((s) => {
      if (generation === projectGeneration && app.semantic == null) app.semantic = s;
    })
    .catch(() => {});
}

export function resetProject() {
  projectGeneration++;
  app.project = null;
  app.plainRoot = null;
  app.selection = null;
  app.viewerTabs = EMPTY_TABS;
  app.navHistory = EMPTY_HISTORY;
  // The modals about the project go with it; Settings and the palette stay.
  if (app.modal && app.modal.kind !== "settings" && app.modal.kind !== "palette") app.modal = null;
  app.index = null;
  app.semantic = null;
  app.editor = { running: false, external: false, connected: false, discoveryError: null };
  app.liveCoding = false;
  app.debugPhase = "none";
  app.debugAttached = false;
  app.build = { running: false, label: "" };
  app.run = { running: false };
  for (const c of Object.values(consoles)) c.clear();
  problems.clear();
}

let layoutTimer: ReturnType<typeof setTimeout> | undefined;
let lastSavedLayout = "";

/** Saves the layout and viewer tabs of the open project, debounced (a split drag fires often). */
export function persistLayout() {
  if (!app.project && !app.plainRoot) return;
  const saved = { ...toSaved({ ...$state.snapshot(app.layout), tab: app.tab }), ...toSavedTabs(app.viewerTabs) };
  // Recording a tab's scroll changes nothing saved: no write.
  const json = JSON.stringify(saved);
  if (json === lastSavedLayout) return;
  lastSavedLayout = json;
  clearTimeout(layoutTimer);
  layoutTimer = setTimeout(() => void api.setLayout(saved).catch(() => {}), 400);
}

/** Opens a modal in place of the one open, if any (not over a clean that runs). */
export function openModal(modal: Modal) {
  if (app.modal?.kind === "clean" && app.modal.busy) return;
  app.modal = modal;
}

/** Closes the modal, or only a modal of this kind (a picker closing itself leaves another one alone). */
export function closeModal(kind?: ModalKind) {
  if (!app.modal) return;
  if (kind && app.modal.kind !== kind) return;
  if (app.modal.kind === "clean" && app.modal.busy) return;
  app.modal = null;
}

/** The open modal's kind, or null. */
export function modalKind(): ModalKind | null {
  return app.modal?.kind ?? null;
}

export function moduleEnabled(id: string): boolean {
  return app.modules.some((m) => m.manifest.id === id && m.enabled);
}
