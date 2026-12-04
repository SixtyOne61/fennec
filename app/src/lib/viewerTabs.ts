// Tabs of the file viewer (not the bottom panel tabs, see `tabs.ts`).
// Pure functions on an immutable value: the UI keeps one in `app.viewerTabs`.

/** Beyond this, the least recently used unpinned tab is closed. */
export const MAX_TABS = 15;

export interface ViewerTab {
  path: string;
  /** Line last navigated to (1-based), if any. */
  line: number | null;
  column: number | null;
  pinned: boolean;
  /** Scroll offset in pixels, recorded when the tab stops being active. */
  scroll: number | null;
}

export interface ViewerTabs {
  /** Display order: pinned tabs first. */
  tabs: ViewerTab[];
  /** Path of the active tab, as stored in its tab. */
  active: string | null;
  /** Paths, most recently used first. */
  mru: string[];
}

/** One tab as saved in the per-project layout. */
export interface SavedViewerTab {
  path: string;
  line: number | null;
  pinned: boolean;
}

export const EMPTY_TABS: ViewerTabs = { tabs: [], active: null, mru: [] };

/** Windows paths: case-insensitive, either slash. */
export function pathKey(path: string): string {
  return path.replace(/\//g, "\\").toLowerCase();
}

function samePath(a: string, b: string): boolean {
  return pathKey(a) === pathKey(b);
}

function find(s: ViewerTabs, path: string): ViewerTab | undefined {
  return s.tabs.find((t) => samePath(t.path, path));
}

export function activeTab(s: ViewerTabs): ViewerTab | null {
  return s.active == null ? null : (find(s, s.active) ?? null);
}

function touch(mru: string[], path: string): string[] {
  return [path, ...mru.filter((p) => !samePath(p, path))];
}

/** Pinned tabs first; order kept otherwise. */
function pinnedFirst(tabs: ViewerTab[]): ViewerTab[] {
  return [...tabs.filter((t) => t.pinned), ...tabs.filter((t) => !t.pinned)];
}

/** Closes least recently used unpinned tabs (never `keep`) until under the maximum. */
function evict(s: ViewerTabs, keep: string): ViewerTabs {
  let { tabs, mru } = s;
  while (tabs.length > MAX_TABS) {
    const pinned = new Set(tabs.filter((t) => t.pinned).map((t) => pathKey(t.path)));
    const victim = [...mru].reverse().find((p) => !samePath(p, keep) && !pinned.has(pathKey(p)));
    if (!victim) break;
    tabs = tabs.filter((t) => !samePath(t.path, victim));
    mru = mru.filter((p) => !samePath(p, victim));
  }
  return { ...s, tabs, mru };
}

/**
 * Opens `path` in a tab, or switches to its tab if it is already open.
 * A `line` moves the tab to that line; `null` keeps the tab's own.
 */
export function openTab(s: ViewerTabs, path: string, line: number | null, column: number | null = null): ViewerTabs {
  const existing = find(s, path);
  if (existing) {
    const tabs = s.tabs.map((t) => (t === existing && line != null ? { ...t, line, column } : t));
    return { tabs, active: existing.path, mru: touch(s.mru, existing.path) };
  }
  const tab: ViewerTab = { path, line, column: line != null ? column : null, pinned: false, scroll: null };
  return evict({ tabs: [...s.tabs, tab], active: path, mru: touch(s.mru, path) }, path);
}

export function activateTab(s: ViewerTabs, path: string): ViewerTabs {
  const tab = find(s, path);
  if (!tab) return s;
  return { ...s, active: tab.path, mru: touch(s.mru, tab.path) };
}

/** Closes a tab; closing the active one activates the most recently used other tab. */
export function closeTab(s: ViewerTabs, path: string): ViewerTabs {
  const tab = find(s, path);
  if (!tab) return s;
  const tabs = s.tabs.filter((t) => t !== tab);
  const mru = s.mru.filter((p) => !samePath(p, tab.path));
  const active = s.active != null && samePath(s.active, tab.path) ? (mru[0] ?? null) : s.active;
  return { tabs, active, mru };
}

/**
 * Closes the unpinned tabs `drop` selects. If the active tab goes, `fallback`
 * becomes active when it is still open, else the most recently used tab left.
 */
function closeUnpinned(s: ViewerTabs, drop: (t: ViewerTab, i: number) => boolean, fallback: string | null): ViewerTabs {
  const tabs = s.tabs.filter((t, i) => t.pinned || !drop(t, i));
  if (tabs.length === s.tabs.length) return s;
  const open = (p: string) => tabs.some((t) => samePath(t.path, p));
  const mru = s.mru.filter(open);
  let active = s.active != null && open(s.active) ? s.active : null;
  if (active == null) active = fallback != null && open(fallback) ? (find(s, fallback)?.path ?? null) : (mru[0] ?? null);
  return { tabs, active, mru: active == null ? mru : touch(mru, active) };
}

/** Tab menu "Close others": every unpinned tab but `path`, which becomes active. */
export function closeOtherTabs(s: ViewerTabs, path: string): ViewerTabs {
  const tab = find(s, path);
  if (!tab) return s;
  return activateTab(closeUnpinned(s, (t) => t !== tab, tab.path), tab.path);
}

/** Tab menu "Close to the right": the unpinned tabs after `path`. */
export function closeTabsToRight(s: ViewerTabs, path: string): ViewerTabs {
  const at = s.tabs.findIndex((t) => samePath(t.path, path));
  if (at < 0) return s;
  return closeUnpinned(s, (_t, i) => i > at, s.tabs[at].path);
}

/** Tab menu "Close all": pinned tabs stay. */
export function closeAllTabs(s: ViewerTabs): ViewerTabs {
  return closeUnpinned(s, () => true, null);
}

/** Ctrl+Tab: the tab used before the active one. */
export function previousTab(s: ViewerTabs): ViewerTabs {
  return s.mru.length < 2 ? s : activateTab(s, s.mru[1]);
}

/** Pins at the end of the pinned tabs; unpins to the start of the others. */
export function togglePin(s: ViewerTabs, path: string): ViewerTabs {
  const tab = find(s, path);
  if (!tab) return s;
  const others = s.tabs.filter((t) => t !== tab);
  const pinned = others.filter((t) => t.pinned);
  const rest = others.filter((t) => !t.pinned);
  const tabs = tab.pinned ? [...pinned, { ...tab, pinned: false }, ...rest] : [...pinned, { ...tab, pinned: true }, ...rest];
  return { ...s, tabs };
}

export function setScroll(s: ViewerTabs, path: string, scroll: number): ViewerTabs {
  const tab = find(s, path);
  if (!tab) return s;
  return { ...s, tabs: s.tabs.map((t) => (t === tab ? { ...t, scroll } : t)) };
}

/** What is saved per project. Columns, scroll and MRU order are not. */
export function toSavedTabs(s: ViewerTabs): { viewerTabs: SavedViewerTab[]; activeViewerTab: string | null } {
  return {
    viewerTabs: s.tabs.map((t) => ({ path: t.path, line: t.line, pinned: t.pinned })),
    activeViewerTab: s.active,
  };
}

/**
 * Tabs from a saved layout, checked: a hand-edited or outdated state file
 * never breaks the viewer. Missing files are dropped by the backend.
 */
export function restoreTabs(saved: unknown, active: unknown): ViewerTabs {
  if (!Array.isArray(saved)) return EMPTY_TABS;
  const tabs: ViewerTab[] = [];
  for (const x of saved as unknown[]) {
    if (typeof x !== "object" || x == null) continue;
    const { path, line, pinned } = x as Record<string, unknown>;
    if (typeof path !== "string" || path === "" || tabs.some((t) => samePath(t.path, path))) continue;
    const okLine = typeof line === "number" && Number.isInteger(line) && line > 0 ? line : null;
    tabs.push({ path, line: okLine, column: null, pinned: pinned === true, scroll: null });
  }
  let ordered = pinnedFirst(tabs);
  const pinnedCount = ordered.filter((t) => t.pinned).length;
  ordered = ordered.slice(0, Math.max(MAX_TABS, pinnedCount));
  if (ordered.length === 0) return EMPTY_TABS;
  const current = (typeof active === "string" && ordered.find((t) => samePath(t.path, active))) || ordered[0];
  return {
    tabs: ordered,
    active: current.path,
    mru: [current.path, ...ordered.filter((t) => t !== current).map((t) => t.path)],
  };
}
