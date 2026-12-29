// The `debug` module in the frontend: loaded with import() only once the
// module is on (ADR-0002). Follows the debug events of the window; the
// Debug console itself is a pane of the bottom panel, the breakpoint
// gutter is `viewerBreakpoints.svelte.ts`.

import { untrack } from "svelte";
import { SvelteSet } from "svelte/reactivity";
import {
  emptyLocals,
  toRestore,
  unavailableKey,
  variableAt,
  withLoading,
  withPage,
  type LocalsState,
} from "./debugLocals";
import { copyText, type CopyAnchor } from "./clipboard";
import { errorMessage, t } from "./i18n.svelte";
import { api } from "./ipc";
import {
  EMPTY_DEBUG,
  betterDebugConfiguration,
  breakpointsOf,
  canHaveBreakpoints,
  canOpenFrame,
  endedError,
  fromStatus,
  reduce,
  selectFrame,
  stackText,
  stopShow,
  symbolsNoticeKeys,
  toggledLines,
  withStackPage,
  type DebugView,
} from "./debugState";
import { pathKey } from "./viewerTabs";
import type { DebugStepKind, DebugVariable, DebugVariables } from "./ipc";
import { app, currentProjectGeneration, onDebugEvent, problems, revealLine, showError, switchTabAuto, toast, viewerCursor } from "./state.svelte";

/**
 * Replaced as a whole, never changed in place, so raw: a deep state would wrap
 * every frame of every stop, and those of past stops would stay in memory.
 */
class DebugStore {
  view = $state.raw<DebugView>(EMPTY_DEBUG);
}
export const debug = new DebugStore();

let started = false;
/** Project the view belongs to: another one starts empty. */
let generation = -1;
/**
 * The session already stopped once (its Debug panel was opened then):
 * session state, not layout. A new session starts fresh.
 */
let stoppedThisSession = false;

function current(): DebugView {
  if (generation !== currentProjectGeneration()) {
    generation = currentProjectGeneration();
    debug.view = EMPTY_DEBUG;
    stoppedThisSession = false;
  }
  return debug.view;
}

/** Reads the whole state again (the module loads, a project opens). */
async function refresh() {
  const asked = currentProjectGeneration();
  try {
    const status = await api.debug.status();
    if (asked !== currentProjectGeneration()) return;
    current();
    debug.view = fromStatus(status);
  } catch (e) {
    showError(e);
  }
}

/**
 * Starts following the debug events (once), and reads the state: called
 * when the module loads and each time it is turned on again (the backend
 * forgot the breakpoints when it was off, and loaded the saved ones back).
 */
export async function startDebug(): Promise<void> {
  if (!started) {
    started = true;
    onDebugEvent((e) => {
      debug.view = reduce(current(), e);
      if (e.type === "debugEnded" || (e.type === "debugState" && (e.phase === "none" || e.phase === "starting"))) {
        stoppedThisSession = false;
      }
      if (e.type === "debugStopped") {
        showStop();
      } else if (e.type === "debugEnded") {
        const error = endedError(e);
        if (error) toast({ severity: "error", title: t("debug.failed"), message: "key" in error ? t(error.key) : error.text });
      } else if (e.type === "debugSymbolsMissing") {
        const keys = symbolsNoticeKeys(e.kind);
        const engine = e.engine;
        toast({
          severity: "info",
          title: t(keys.title),
          message: t(keys.message),
          sticky: true,
          action: { label: t("debug.symbols.off"), run: () => void api.debug.symbolsNoticeOff(engine).catch(showError) },
        });
      }
    });
    // Another project in the window: its breakpoints and its roots.
    $effect.root(() => {
      let first = true;
      $effect(() => {
        void app.project;
        if (first) first = false;
        else untrack(() => void refresh());
      });
    });
  }
  await refresh();
}

// ------------------------------------------------------- execution control

/**
 * A stop: the viewer opens its file at its line (highlighted by the
 * breakpoint gutter until the debuggee runs again), every time. The Debug
 * console and the Debug side panel show as `stopShow` says: the user's
 * tab and a panel they closed win over a step. The backend brought the
 * window to the front.
 */
function showStop() {
  const stop = debug.view.stop;
  if (!stop) return;
  const show = stopShow(stop, app.tab, problems.size, !stoppedThisSession);
  stoppedThisSession = true;
  if (show.tab) switchTabAuto(show.tab);
  else app.activity.debug = true;
  if (show.openPanel) app.layout.debugPanelOpen = true;
  if (stop.location) revealLine(stop.location.path, stop.location.line);
}

/** Palette "Show / hide the Debug panel". */
export function toggleDebugPanel() {
  app.layout.debugPanelOpen = !app.layout.debugPanelOpen;
}

// ------------------------------------------------------------ call stack

/** A "Load more" is on its way (one at a time). */
let loadingFrames = false;

/** "Load more": the next page of frames of the current stop. */
export async function loadMoreFrames() {
  const stop = debug.view.stop;
  if (!stop || loadingFrames || app.debugPhase !== "paused") return;
  loadingFrames = true;
  try {
    const page = await api.debug.stack(stop.seq, stop.frames.length);
    // Dropped if the debuggee went on meanwhile.
    debug.view = withStackPage(current(), page);
  } catch (e) {
    // The debuggee went on: the stack is gone anyway.
    if (app.debugPhase === "paused" && debug.view.stop?.seq === stop.seq) showError(e);
  } finally {
    loadingFrames = false;
  }
}

/**
 * A click on frame `index`: shows its line and selects it (for its
 * locals). Frames whose file is not on this machine are not clickable.
 */
export function openFrame(index: number) {
  const v = current();
  const frame = v.stop?.frames[index];
  if (!frame || !canOpenFrame(frame)) return;
  debug.view = selectFrame(v, index);
  revealLine(frame.path!, frame.line);
}

/** Copies the call stack read so far as text. */
export function copyStack(anchor?: CopyAnchor | null) {
  const stop = debug.view.stop;
  if (!stop) return;
  void copyText(stackText(stop.frames), { anchor });
}

// ---------------------------------------------------------------- locals

/**
 * The Locals section: the selected frame's variables, and what is
 * expanded (by key: names and rank, kept from stop to stop for this window).
 */
class LocalsStore {
  /** Raw for the same reason as `DebugStore.view`. */
  state = $state.raw<LocalsState | null>(null);
}
export const locals = new LocalsStore();
export const expandedLocals = new SvelteSet<string>();

/** `state` is still the one shown (the stop and the frame did not change). */
function isShown(state: LocalsState): boolean {
  const s = locals.state;
  return s != null && s.stop === state.stop && s.frame === state.frame;
}

/** Applies `update` to the shown state if it is still `state`'s stop and frame. */
function updateLocals(state: LocalsState, update: (s: LocalsState) => LocalsState) {
  if (locals.state && isShown(state)) locals.state = update(locals.state);
}

/**
 * Reads the locals of the selected frame when the stop or the selected
 * frame changed (called by the Debug panel while it shows, so nothing is
 * read while it is closed), then opens again what was expanded.
 */
export async function syncLocals() {
  const stop = debug.view.stop;
  const frame = app.debugPhase === "paused" ? stop?.frames[stop.selected] : undefined;
  if (!stop || !frame) {
    locals.state = null;
    return;
  }
  if (locals.state?.stop === stop.seq && locals.state.frame === stop.selected) return;
  const state = emptyLocals(stop.seq, stop.selected);
  locals.state = state;
  try {
    const page = await api.debug.locals(stop.seq, frame.id);
    updateLocals(state, (s) => withPage(s, "", page));
    await restoreExpanded(state, "");
  } catch (e) {
    updateLocals(state, (s) => ({ ...withLoading(s, "", false), error: errorMessage(e) }));
  }
}

/** Reads a page of the children of `key` (`reference`) from `start`. */
async function readChildren(state: LocalsState, key: string, reference: number, start: number): Promise<DebugVariables | null> {
  updateLocals(state, (s) => withLoading(s, key, true));
  try {
    const page = await api.debug.variables(state.stop, reference, start);
    updateLocals(state, (s) => withPage(s, key, page));
    return page;
  } catch (e) {
    updateLocals(state, (s) => withLoading(s, key, false));
    // The debuggee went on: the values are gone anyway.
    if (isShown(state) && app.debugPhase === "paused") showError(e);
    return null;
  }
}

/** Reads the children of the values under `parent` that were expanded at an earlier stop. */
async function restoreExpanded(state: LocalsState, parent: string) {
  if (!locals.state || !isShown(state)) return;
  for (const { key, reference } of toRestore(locals.state, parent, expandedLocals)) {
    if (await readChildren(state, key, reference, 0)) await restoreExpanded(state, key);
  }
}

/** A click on a value's arrow: shows or hides its members (read the first time). */
export function toggleLocal(key: string) {
  const state = locals.state;
  if (!state) return;
  if (expandedLocals.has(key)) {
    expandedLocals.delete(key);
    return;
  }
  const variable = variableAt(state, key);
  if (!variable || variable.reference <= 0) return;
  expandedLocals.add(key);
  if (!state.children[key] && !state.loading.includes(key)) {
    void readChildren(state, key, variable.reference, 0).then((page) => {
      if (page) void restoreExpanded(state, key);
    });
  }
}

/** "Load more" under `key` ("" for the frame's locals). */
export function loadMoreLocals(key: string) {
  const state = locals.state;
  const children = state?.children[key];
  if (!state || !children?.more || state.loading.includes(key)) return;
  void readChildren(state, key, children.reference, children.variables.length);
}

/** The text of a value as shown (a value that cannot be read, named). */
export function valueText(v: DebugVariable): string {
  return v.unavailable ? t(unavailableKey(v.unavailable)) : v.value;
}

/** "Copy value": to the clipboard only, never anywhere else. */
export function copyValue(v: DebugVariable, anchor?: CopyAnchor | null) {
  void copyText(valueText(v), { anchor });
}

/** Continue (F5 while paused). */
export function debugContinue() {
  if (app.debugPhase === "paused") void api.debug.continue().catch(showError);
}

/** Pause (Ctrl+Alt+Pause) while the debuggee runs. */
export function debugPause() {
  if (app.debugPhase === "running") void api.debug.pause().catch(showError);
}

/** Step over (F10), into (F11), out (Shift+F11) while paused. */
export function debugStep(kind: DebugStepKind) {
  if (app.debugPhase === "paused") void api.debug.step(kind).catch(showError);
}

// --------------------------------------------------------------- launch

/** The configuration to debug with instead of the selected one, if any. */
export function debugConfigurationHint(): string | null {
  const s = app.selection;
  const info = app.project?.info;
  return s && info ? betterDebugConfiguration(s.configuration, info.configurations) : null;
}

/** Selects `configuration` (the hint's button). */
async function switchConfiguration(configuration: string) {
  if (!app.selection) return;
  app.selection.configuration = configuration;
  try {
    await api.setSelection($state.snapshot(app.selection), app.runMode);
  } catch (e) {
    showError(e);
  }
}

/**
 * Debug (Alt+F5): builds like Play, then starts the editor under the
 * debugger. With Development selected, a hint suggests DebugGame; it never
 * blocks.
 */
export async function debugPlay() {
  if (!app.project || app.launching) return;
  const better = debugConfigurationHint();
  if (better) {
    toast({
      severity: "info",
      title: t("debug.hint.development"),
      message: "",
      action: { label: t("debug.hint.switch", { configuration: better }), run: () => void switchConfiguration(better) },
    });
  }
  app.launching = true;
  try {
    await api.debug.play();
  } catch (e) {
    showError(e);
  } finally {
    app.launching = false;
  }
}

// ---------------------------------------------------------- breakpoints

/** Adds or removes the breakpoint on `line` of `path`. */
export async function toggleBreakpoint(path: string, line: number) {
  const v = current();
  const lines = toggledLines(breakpointsOf(v, path), line);
  // At once in the gutter (unbound); the backend's event follows.
  const breakpoints = { ...v.breakpoints };
  if (lines.length) breakpoints[pathKey(path)] = lines.map((l) => ({ line: l, verified: false, boundLine: null, message: null }));
  else delete breakpoints[pathKey(path)];
  debug.view = { ...v, breakpoints };
  try {
    await api.debug.setBreakpoints(path, lines);
  } catch (e) {
    showError(e);
    void refresh();
  }
}

/** F9: the cursor line of the viewer. */
export function toggleBreakpointAtCursor() {
  const c = viewerCursor();
  if (!c) return;
  if (!canHaveBreakpoints(c.path, current().roots)) {
    toast({ severity: "info", title: t("debug.notBreakpointFile"), message: "" });
    return;
  }
  void toggleBreakpoint(c.path, c.line);
}

/** Palette "Remove all breakpoints". */
export async function removeAllBreakpoints() {
  try {
    await api.debug.clearBreakpoints();
  } catch (e) {
    showError(e);
  }
}
