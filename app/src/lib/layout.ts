// Workspace layout remembered per project: checked on restore, so a
// hand-edited or outdated state file never breaks the workspace.
import type { Layout, Pane } from "./ipc";
import type { Tab } from "./tabs";

export const SPLIT_MIN = 15;
export const SPLIT_MAX = 85;
export const DEFAULT_SPLIT = 55;
export const DEFAULT_HIDDEN_LEVELS: readonly string[] = ["v"];
const LEVELS = new Set(["v", "l", "d", "w", "e"]);
const PANES: readonly Pane[] = ["build", "run", "editor"];

/** The layout as the UI uses it: every value present and valid. */
export interface WorkspaceLayout {
  viewerSplit: number;
  tab: Tab;
  hiddenLevels: Record<Pane, string[]>;
  groupProblemsByFile: boolean;
}

export function clampSplit(n: number): number {
  return Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, n));
}

export function sanitizeLayout(l: Partial<Layout> | null | undefined, tabs: readonly Tab[], defaultTab: Tab): WorkspaceLayout {
  const split = typeof l?.viewerSplit === "number" && Number.isFinite(l.viewerSplit) ? clampSplit(l.viewerSplit) : DEFAULT_SPLIT;
  const tab = tabs.find((t) => t === l?.tab) ?? defaultTab;
  const hiddenLevels = {} as Record<Pane, string[]>;
  for (const p of PANES) {
    const saved = l?.hiddenLevels?.[p];
    hiddenLevels[p] = Array.isArray(saved) ? [...new Set(saved.filter((x) => LEVELS.has(x)))] : [...DEFAULT_HIDDEN_LEVELS];
  }
  return { viewerSplit: split, tab, hiddenLevels, groupProblemsByFile: l?.groupProblemsByFile === true };
}

/** What is saved. Search text and scroll position are not. */
export function toSaved(l: WorkspaceLayout): Layout {
  return {
    viewerSplit: Math.round(l.viewerSplit * 10) / 10,
    tab: l.tab,
    hiddenLevels: { ...l.hiddenLevels },
    groupProblemsByFile: l.groupProblemsByFile,
  };
}
