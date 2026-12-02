// Back / Forward navigation history of the viewer: one per window, across
// tabs, in memory only. Pure functions on an immutable value: the UI keeps
// one in `app.navHistory` and records navigations (see `navigate`), not tab
// clicks or scrolling.
import { pathKey } from "./viewerTabs";

/** Beyond this, the oldest entries are dropped. */
export const MAX_HISTORY = 100;

export interface Location {
  path: string;
  /** 1-based line, if known. */
  line: number | null;
}

export interface NavHistory {
  entries: Location[];
  /** Index of the current entry, -1 when empty. */
  index: number;
}

export const EMPTY_HISTORY: NavHistory = { entries: [], index: -1 };

export function current(h: NavHistory): Location | null {
  return h.entries[h.index] ?? null;
}

export function canGoBack(h: NavHistory): boolean {
  return h.index > 0;
}

export function canGoForward(h: NavHistory): boolean {
  return h.index < h.entries.length - 1;
}

function sameFile(a: Location, b: Location): boolean {
  return pathKey(a.path) === pathKey(b.path);
}

function same(a: Location, b: Location): boolean {
  return sameFile(a, b) && a.line === b.line;
}

/** Appends after the current entry, dropping the forward ones; merged if identical to the current one. */
function append(h: NavHistory, to: Location): NavHistory {
  const cur = current(h);
  if (cur && same(cur, to)) return h;
  const entries = [...h.entries.slice(0, h.index + 1), to];
  const drop = Math.max(0, entries.length - MAX_HISTORY);
  return { entries: entries.slice(drop), index: entries.length - 1 - drop };
}

/**
 * Records where the user is before they leave: the current entry takes the
 * line they moved to in its file; a file reached without a navigation (a tab
 * click) becomes an entry of its own.
 */
function leave(h: NavHistory, from: Location | null): NavHistory {
  if (!from) return h;
  const cur = current(h);
  if (cur && sameFile(cur, from)) {
    if (from.line == null || from.line === cur.line) return h;
    const entries = h.entries.map((e, i) => (i === h.index ? { ...e, line: from.line } : e));
    return { ...h, entries };
  }
  return append(h, from);
}

/** A navigation to `to`, from the location `from` the user is leaving, if known. */
export function push(h: NavHistory, to: Location, from: Location | null = null): NavHistory {
  return append(leave(h, from), to);
}

/** Moves to the previous entry; `h` itself at the start. */
export function back(h: NavHistory, from: Location | null = null): NavHistory {
  const left = leave(h, from);
  return left.index > 0 ? { ...left, index: left.index - 1 } : h;
}

/** Moves to the next entry; `h` itself at the end. */
export function forward(h: NavHistory, from: Location | null = null): NavHistory {
  if (!canGoForward(h)) return h;
  // A file reached by a tab click is not recorded: it would drop the forward entries.
  const cur = current(h);
  const left = cur && from && sameFile(cur, from) ? leave(h, from) : h;
  return { ...left, index: left.index + 1 };
}
