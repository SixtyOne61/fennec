// Workspace layout remembered per project: checked on restore, so a
// hand-edited or outdated state file never breaks the workspace.
import { sanitizeExpandedFolders } from "./fileTree";
import type { Layout, Pane } from "./ipc";
import { SEARCH_MODES, type SearchMode } from "./semanticView";
import type { Tab } from "./tabs";

export const SPLIT_MIN = 15;
export const SPLIT_MAX = 85;
export const DEFAULT_SPLIT = 55;
export const DEFAULT_HIDDEN_LEVELS: readonly string[] = ["v"];
const LEVELS = new Set(["v", "l", "d", "w", "e"]);
const PANES: readonly Pane[] = ["build", "run", "editor", "debug"];
export const SIDEBAR_MIN = 160;
export const SIDEBAR_MAX = 800;
export const DEFAULT_SIDEBAR_WIDTH = 280;
export const AI_PANEL_MIN = 260;
export const AI_PANEL_MAX = 800;
export const DEFAULT_AI_PANEL_WIDTH = 380;
export const DEBUG_PANEL_MIN = 220;
export const DEBUG_PANEL_MAX = 800;
export const DEFAULT_DEBUG_PANEL_WIDTH = 340;
export type SidebarView = "files" | "search";
export const SIDEBAR_VIEWS: readonly SidebarView[] = ["files", "search"];

/** The layout as the UI uses it: every value present and valid. */
export interface WorkspaceLayout {
  viewerSplit: number;
  tab: Tab;
  hiddenLevels: Record<Pane, string[]>;
  groupProblemsByFile: boolean;
  sidebarVisible: boolean;
  /** Pixels. */
  sidebarWidth: number;
  sidebarView: SidebarView;
  /** Expanded folders of the file tree, relative, parents first. */
  expandedFolders: string[];
  searchMode: SearchMode;
  /** The AI side panel on the right of the viewer. */
  aiPanelOpen: boolean;
  /** Pixels. */
  aiPanelWidth: number;
  /** The Debug side panel (module `debug`), during a debug session. */
  debugPanelOpen: boolean;
  /** Pixels. */
  debugPanelWidth: number;
  /** The call stack shows the engine's frames (else only the project's and the boundaries). */
  debugEngineFrames: boolean;
}

export function clampSplit(n: number): number {
  return Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, n));
}

export function clampSidebarWidth(n: number): number {
  return Math.round(Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, n)));
}

export function clampAiPanelWidth(n: number): number {
  return Math.round(Math.min(AI_PANEL_MAX, Math.max(AI_PANEL_MIN, n)));
}

export function clampDebugPanelWidth(n: number): number {
  return Math.round(Math.min(DEBUG_PANEL_MAX, Math.max(DEBUG_PANEL_MIN, n)));
}

export function sanitizeLayout(l: Partial<Layout> | null | undefined, tabs: readonly Tab[], defaultTab: Tab): WorkspaceLayout {
  const split = typeof l?.viewerSplit === "number" && Number.isFinite(l.viewerSplit) ? clampSplit(l.viewerSplit) : DEFAULT_SPLIT;
  const tab = tabs.find((t) => t === l?.tab) ?? defaultTab;
  const hiddenLevels = {} as Record<Pane, string[]>;
  for (const p of PANES) {
    const saved = l?.hiddenLevels?.[p];
    hiddenLevels[p] = Array.isArray(saved) ? [...new Set(saved.filter((x) => LEVELS.has(x)))] : [...DEFAULT_HIDDEN_LEVELS];
  }
  const width = l?.sidebarWidth;
  return {
    viewerSplit: split,
    tab,
    hiddenLevels,
    groupProblemsByFile: l?.groupProblemsByFile === true,
    // Old state files have no sidebar fields: shown, default width, Files.
    sidebarVisible: l?.sidebarVisible !== false,
    sidebarWidth: typeof width === "number" && Number.isFinite(width) ? clampSidebarWidth(width) : DEFAULT_SIDEBAR_WIDTH,
    sidebarView: SIDEBAR_VIEWS.find((v) => v === l?.sidebarView) ?? "files",
    expandedFolders: sanitizeExpandedFolders(l?.expandedFolders),
    searchMode: SEARCH_MODES.find((m) => m === l?.searchMode) ?? "text",
    // Old state files: closed, default width.
    aiPanelOpen: l?.aiPanelOpen === true,
    aiPanelWidth:
      typeof l?.aiPanelWidth === "number" && Number.isFinite(l.aiPanelWidth) ? clampAiPanelWidth(l.aiPanelWidth) : DEFAULT_AI_PANEL_WIDTH,
    // Old state files: shown, default width, engine frames shown.
    debugPanelOpen: l?.debugPanelOpen !== false,
    debugPanelWidth:
      typeof l?.debugPanelWidth === "number" && Number.isFinite(l.debugPanelWidth)
        ? clampDebugPanelWidth(l.debugPanelWidth)
        : DEFAULT_DEBUG_PANEL_WIDTH,
    debugEngineFrames: l?.debugEngineFrames !== false,
  };
}

/** What is saved (the viewer tabs come from `toSavedTabs`). Search text and scroll position are not. */
export function toSaved(l: WorkspaceLayout): Omit<Layout, "viewerTabs" | "activeViewerTab"> {
  return {
    viewerSplit: Math.round(l.viewerSplit * 10) / 10,
    tab: l.tab,
    hiddenLevels: { ...l.hiddenLevels },
    groupProblemsByFile: l.groupProblemsByFile,
    sidebarVisible: l.sidebarVisible,
    sidebarWidth: Math.round(l.sidebarWidth),
    sidebarView: l.sidebarView,
    expandedFolders: [...l.expandedFolders],
    searchMode: l.searchMode,
    aiPanelOpen: l.aiPanelOpen,
    aiPanelWidth: Math.round(l.aiPanelWidth),
    debugPanelOpen: l.debugPanelOpen,
    debugPanelWidth: Math.round(l.debugPanelWidth),
    debugEngineFrames: l.debugEngineFrames,
  };
}
