// State of the `debug` module in the frontend, as a pure reducer over the
// backend's debug events (module code: imported only by `debug.svelte.ts`
// and the viewer's breakpoint gutter).
import type { DebugBreakpoint, DebugEngineKind, DebugFrame, DebugLocation, DebugPhase, DebugStack, DebugStatus } from "./ipc";
import type { DebugEvent } from "./state.svelte";
import { tabOnStart, type Tab } from "./tabs";
import { pathKey } from "./viewerTabs";

export type { DebugEvent };

export interface DebugStop {
  /** Counts the stops of the window: more frames are asked for this one. */
  seq: number;
  threadId: number;
  /** `breakpoint`, `step`, `pause`, `exception`... */
  reason: string;
  description: string | null;
  text: string | null;
  /** The first frame with a source file on this machine. */
  location: DebugLocation | null;
  /** The call stack read so far, from the top. */
  frames: DebugFrame[];
  /** Frames of the whole stack ("Load more" until they are all read). */
  totalFrames: number;
  /** Index of the selected frame (its line is highlighted; its locals are shown). */
  selected: number;
}

export interface DebugView {
  phase: DebugPhase;
  /** Stop detaches instead of killing. */
  attached: boolean;
  /** The current stop, while paused. */
  stop: DebugStop | null;
  /** Breakpoints by file, keyed by `pathKey` (case and `/` `\` ignored). */
  breakpoints: Record<string, DebugBreakpoint[]>;
  /** Folders whose C++ files take breakpoints (project root, engine's `Engine`). */
  roots: string[];
}

export const EMPTY_DEBUG: DebugView = { phase: "none", attached: false, stop: null, breakpoints: {}, roots: [] };

export function fromStatus(s: DebugStatus): DebugView {
  const breakpoints: Record<string, DebugBreakpoint[]> = {};
  for (const f of s.files) if (f.breakpoints.length) breakpoints[pathKey(f.path)] = f.breakpoints;
  return { phase: s.phase, attached: s.attached, stop: null, breakpoints, roots: s.breakpointRoots };
}

/** The view after `e`. */
export function reduce(v: DebugView, e: DebugEvent): DebugView {
  switch (e.type) {
    case "debugState":
      // A stop holds only while paused.
      return { ...v, phase: e.phase, attached: e.attached, stop: e.phase === "paused" ? v.stop : null };
    case "debugStopped":
      // Late (the stack is read first): the debuggee may have gone on.
      if (v.phase !== "paused") return v;
      return {
        ...v,
        stop: {
          seq: e.stop,
          threadId: e.threadId,
          reason: e.reason,
          description: e.description,
          text: e.text,
          location: e.location,
          frames: e.stack?.frames ?? [],
          totalFrames: e.stack?.total ?? 0,
          // The frame the viewer shows.
          selected: e.location?.frame ?? 0,
        },
      };
    case "debugBreakpoints": {
      const breakpoints = { ...v.breakpoints };
      const key = pathKey(e.file.path);
      if (e.file.breakpoints.length) breakpoints[key] = e.file.breakpoints;
      else delete breakpoints[key];
      return { ...v, breakpoints };
    }
    case "debugEnded":
      return { ...v, phase: "none", attached: false, stop: null };
    case "debugSymbolsMissing":
      return v;
  }
}

// ------------------------------------------------------------ call stack

/** The view with a page of frames added ("Load more"), if it follows those of the current stop. */
export function withStackPage(v: DebugView, page: DebugStack): DebugView {
  const stop = v.stop;
  if (v.phase !== "paused" || !stop || page.stop !== stop.seq || page.start !== stop.frames.length) return v;
  return { ...v, stop: { ...stop, frames: [...stop.frames, ...page.frames], totalFrames: page.total } };
}

/** More frames than those read so far. */
export function hasMoreFrames(stop: DebugStop): boolean {
  return stop.frames.length < stop.totalFrames;
}

/** A frame whose file is on this machine: a click opens it. */
export function canOpenFrame(f: DebugFrame): boolean {
  return f.path != null && f.line > 0;
}

/** The view with frame `index` selected. */
export function selectFrame(v: DebugView, index: number): DebugView {
  const stop = v.stop;
  if (!stop || index < 0 || index >= stop.frames.length || index === stop.selected) return v;
  return { ...v, stop: { ...stop, selected: index } };
}

/** The selected frame of the current stop, while paused. */
export function selectedFrame(v: DebugView): DebugFrame | null {
  return v.phase === "paused" ? (v.stop?.frames[v.stop.selected] ?? null) : null;
}

/** The line the viewer highlights while paused: the selected frame's, else the stop's. */
export function highlightedLocation(v: DebugView): { path: string; line: number } | null {
  if (v.phase !== "paused" || !v.stop) return null;
  const f = selectedFrame(v);
  if (f && canOpenFrame(f)) return { path: f.path!, line: f.line };
  return v.stop.location;
}

/** `File.cpp:42` for a frame with a source line, else null. */
export function frameFileLine(f: DebugFrame): string | null {
  const path = f.path ?? f.pdbPath;
  return path && f.line > 0 ? `${fileName(path)}:${f.line}` : null;
}

/** A row of the call stack: a frame, or engine frames folded away. */
export type StackRow = { kind: "frame"; index: number; frame: DebugFrame } | { kind: "folded"; count: number };

/**
 * The rows of the call stack. With the engine frames shown, every frame;
 * else the project's frames and the boundaries around them (the frame
 * just above and just below each run of project frames), the top frame
 * and the selected one, with each run of hidden frames as one folded row.
 * A stack without project frames is not folded.
 */
export function stackRows(frames: readonly DebugFrame[], showEngine: boolean, selected: number): StackRow[] {
  const project = (i: number) => frames[i]?.origin === "project";
  const fold = !showEngine && frames.some((f) => f.origin === "project");
  const rows: StackRow[] = [];
  let hidden = 0;
  frames.forEach((frame, index) => {
    const keep = !fold || project(index) || project(index - 1) || project(index + 1) || index === 0 || index === selected;
    if (!keep) {
      hidden++;
      return;
    }
    if (hidden) rows.push({ kind: "folded", count: hidden });
    hidden = 0;
    rows.push({ kind: "frame", index, frame });
  });
  if (hidden) rows.push({ kind: "folded", count: hidden });
  return rows;
}

/** The call stack as text, one `function file:line` per frame (all frames read, folded or not). */
export function stackText(frames: readonly DebugFrame[]): string {
  return frames
    .map((f) => {
      const path = f.path ?? f.pdbPath;
      return path && f.line > 0 ? `${f.function} ${path}:${f.line}` : f.function;
    })
    .join("\n");
}

// ------------------------------------------------------- execution control

/** What a stop shows. */
export interface StopShow {
  /** The bottom tab to switch to, or null to stay (the Debug tab then gets an activity badge). */
  tab: Tab | null;
  /** Open the Debug side panel; false leaves it as it is. */
  openPanel: boolean;
}

/**
 * What a stop shows, the user's reading first. The bottom tab follows
 * `tabOnStart` (never away from a Problems panel that has problems); the
 * Debug side panel opens on the session's first stop only, so a panel the
 * user closed stays closed while they step. An exception (a crash, an
 * ensure) is worth interrupting them: it switches and opens anyway.
 */
export function stopShow(stop: Pick<DebugStop, "reason">, current: Tab, problemCount: number, firstStop: boolean): StopShow {
  const exception = stop.reason === "exception";
  return {
    tab: exception ? "debug" : tabOnStart(current, "debug", problemCount),
    openPanel: firstStop || exception,
  };
}

/** An i18n key and its parameters. */
export interface Label {
  key: string;
  params?: Record<string, string | number>;
}

/** A debug break (`int3`): Unreal's ensure and check with a debugger. */
const DEBUG_BREAK = "Debug break";

/** Why the session stopped, for the Debug panel's header. */
export function stopReason(stop: DebugStop): Label {
  switch (stop.reason) {
    case "breakpoint":
      return { key: "debug.reason.breakpoint" };
    case "step":
      return { key: "debug.reason.step" };
    case "pause":
      return { key: "debug.reason.pause" };
    case "exception":
      if (stop.description === DEBUG_BREAK) return { key: "debug.reason.debugBreak" };
      return { key: "debug.reason.exception", params: { what: stop.description ?? stop.text ?? "?" } };
    default:
      return { key: "debug.reason.other", params: { what: stop.reason } };
  }
}

/** The file name of a path. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** The session for the status bar: running, or paused at `file:line`. */
export function sessionLabel(phase: DebugPhase, stop: DebugStop | null): Label | null {
  switch (phase) {
    case "none":
      return null;
    case "starting":
      return { key: "debug.status.starting" };
    case "running":
      return { key: "debug.status.running" };
    case "ending":
      return { key: "debug.status.ending" };
    case "paused":
      return stop?.location
        ? { key: "debug.status.pausedAt", params: { file: fileName(stop.location.path), line: stop.location.line } }
        : { key: "debug.status.paused" };
  }
}

// --------------------------------------------------------------- launch

/**
 * The configuration to suggest instead of `configuration` for debugging,
 * or null: Development optimizes the project's code (its variables may be
 * optimized away), DebugGame does not and keeps the engine fast.
 */
export function betterDebugConfiguration(configuration: string, configurations: readonly string[]): string | null {
  return configuration === "Development" && configurations.includes("DebugGame") ? "DebugGame" : null;
}

/** The i18n keys of the "no engine symbols" notice for an engine of `kind`. */
export function symbolsNoticeKeys(kind: DebugEngineKind): { title: string; message: string } {
  return {
    title: "debug.symbols.title",
    message: kind === "launcher" ? "debug.symbols.launcher" : "debug.symbols.build",
  };
}

/**
 * The error of a session's end for a toast, or null when it ended
 * normally: an i18n key for a denied attach (run Fennec as administrator),
 * else the backend's text.
 */
export function endedError(e: Extract<DebugEvent, { type: "debugEnded" }>): { key: string } | { text: string } | null {
  if (e.error == null) return null;
  return e.accessDenied ? { key: "debug.attachDenied" } : { text: e.error };
}

// ---------------------------------------------------------- breakpoints

/** Extensions of the files that take breakpoints. */
export const BREAKPOINT_EXTENSIONS = ["cpp", "h", "hpp", "inl"];

/** A C++ file (by extension) under one of `roots`: it takes breakpoints. */
export function canHaveBreakpoints(path: string, roots: readonly string[]): boolean {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  if (!BREAKPOINT_EXTENSIONS.includes(ext) || !/[\\/]/.test(path)) return false;
  const file = pathKey(path);
  return roots.some((r) => {
    const root = pathKey(r).replace(/\\+$/, "");
    return root !== "" && file.startsWith(`${root}\\`);
  });
}

/** The breakpoints of `path` in the view. */
export function breakpointsOf(v: DebugView, path: string): DebugBreakpoint[] {
  return v.breakpoints[pathKey(path)] ?? [];
}

/** The line a breakpoint shows on: where it is bound, else where it was set. */
export function shownLine(b: DebugBreakpoint): number {
  return b.verified && b.boundLine != null ? b.boundLine : b.line;
}

/** Why a gutter dot looks the way it does (its tooltip). */
export type MarkTip =
  | { kind: "bound" }
  /** Bound further down, on the next line with code. */
  | { kind: "moved"; set: number }
  /** Not bound: no debug session. */
  | { kind: "noSession" }
  /** Not bound yet: its module is not loaded (or the host has not answered). */
  | { kind: "pending" }
  /** Not bound: the host's reason. */
  | { kind: "message"; message: string };

export interface GutterMark {
  /** Line the dot is drawn on (from 1). */
  line: number;
  /** Filled when bound, hollow otherwise. */
  bound: boolean;
  tip: MarkTip;
}

/** The dots of a file's gutter, by line (one per line, a bound one first). */
export function gutterMarks(bps: readonly DebugBreakpoint[], phase: DebugPhase): GutterMark[] {
  const byLine = new Map<number, GutterMark>();
  for (const b of bps) {
    const line = shownLine(b);
    let tip: MarkTip;
    if (b.verified) tip = line !== b.line ? { kind: "moved", set: b.line } : { kind: "bound" };
    else if (phase === "none") tip = { kind: "noSession" };
    else if (b.message) tip = { kind: "message", message: b.message };
    else tip = { kind: "pending" };
    const mark = { line, bound: b.verified, tip };
    const had = byLine.get(line);
    if (!had || (!had.bound && mark.bound)) byLine.set(line, mark);
  }
  return [...byLine.values()].sort((a, b) => a.line - b.line);
}

/**
 * The lines to set after a toggle on `line`: removes the breakpoints shown
 * or set there, else adds one. Sorted, once each.
 */
export function toggledLines(bps: readonly DebugBreakpoint[], line: number): number[] {
  const hit = bps.filter((b) => b.line === line || shownLine(b) === line);
  const lines = hit.length ? bps.filter((b) => !hit.includes(b)).map((b) => b.line) : [...bps.map((b) => b.line), line];
  return [...new Set(lines)].sort((a, b) => a - b);
}
