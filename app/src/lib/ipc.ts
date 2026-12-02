// Typed wrappers around the Rust commands in `src-tauri/src/commands.rs`.
import { Channel, invoke } from "@tauri-apps/api/core";
import type { FileChange, TreeEntry } from "./fileTree";

export type Severity = "info" | "warning" | "error" | "crash";
export type ProblemSource = "build" | "editor" | "run";
export type Pane = "build" | "run" | "editor";
export type RunMode = "editor" | "game" | "default";

export interface Location {
  file: string;
  line: number;
  column: number | null;
}

export interface Diagnostic {
  severity: Severity;
  code: string | null;
  message: string;
  location: Location | null;
  category: string | null;
  assets: string[];
  details: string[];
}

export interface Problem {
  id: number;
  source: ProblemSource;
  diagnostic: Diagnostic;
  count: number;
  first_seen: number;
  last_seen: number;
}

export interface TargetInfo {
  name: string;
  kind: string;
}

export interface Selection {
  configuration: string;
  platform: string;
  target: string;
}

export interface ProjectInfo {
  provider: string;
  name: string;
  root: string;
  file: string;
  engine: string | null;
  configurations: string[];
  platforms: string[];
  targets: TargetInfo[];
  run_modes: RunMode[];
  default_selection: Selection;
}

export interface OpenedProject {
  info: ProjectInfo;
  selection: Selection;
  runMode: RunMode | null;
  /** Extra arguments for Play / Run, as typed. */
  launchArgs: string;
  mutedCategories: string[];
  remoteEnabledInProject: boolean;
  layout: Layout;
}

/** Workspace layout remembered per project (checked by `sanitizeLayout`). */
export interface Layout {
  viewerSplit: number | null;
  tab: string | null;
  hiddenLevels: Record<string, string[]>;
  groupProblemsByFile: boolean;
  /** Viewer tabs, checked by `restoreTabs` (absent in old state files). */
  viewerTabs?: { path: string; line: number | null; pinned: boolean }[];
  activeViewerTab?: string | null;
  /** Sidebar (absent in old state files). */
  sidebarVisible?: boolean | null;
  sidebarWidth?: number | null;
  sidebarView?: string | null;
  /** Expanded tree folders, relative to the project root, `/`-separated. */
  expandedFolders?: string[];
}

export interface Candidate {
  provider: string;
  file: string;
  score: number;
}

export type Resolution =
  | { kind: "project"; candidate: Candidate }
  | { kind: "choose"; candidates: Candidate[] }
  | { kind: "plainFolder"; root: string };

export type SettingKind =
  | { type: "bool"; default: boolean }
  | { type: "int"; default: number; min: number; max: number }
  | { type: "text"; default: string }
  | { type: "choice"; default: string; options: string[] };

export interface ModuleView {
  manifest: { id: string; name: string; description: string; default_enabled: boolean; dependencies: string[] };
  enabled: boolean;
  schema: { key: string; kind: SettingKind }[];
  values: Record<string, unknown>;
}

export type EditorPreset = "vscode" | "rider" | "visualstudio" | "notepadplusplus" | "sublime" | "custom";

export interface Settings {
  general: {
    language: "auto" | "en" | "fr";
    theme: "auto" | "light" | "dark";
    accent: "blue" | "klein" | "teal" | "indigo";
    external_editor: { preset: EditorPreset; command: string };
    context_menu: boolean;
  };
  notifications: { toast: boolean; os: boolean; os_min_severity: "error" | "warning" };
  /** Exclusions (`.gitignore` syntax, relative to the project root). */
  files: { exclude: string[]; fuzzy_exclude: string[] };
  keybindings: Record<string, string>;
  modules: Record<string, Record<string, unknown>>;
}

export interface RecentProject {
  path: string;
  name: string;
  provider: string;
  last_opened: number;
}

export interface Bootstrap {
  version: string;
  platform: string;
  settings: Settings;
  keybindings: Record<string, string>;
  modules: ModuleView[];
  recent: RecentProject[];
  pendingPath: string | null;
  contextMenu: boolean;
}

/** One console line; short keys match `events.rs`. */
export interface Line {
  t: string;
  /** v verbose, l log, d display, w warning, e error, f fatal, c command, i info */
  l: "v" | "l" | "d" | "w" | "e" | "f" | "c" | "i";
  c?: string;
  p?: number;
}

/** Text search query (`search.rs`). Globs: `.gitignore` syntax, comma-separated. */
export interface SearchQuery {
  pattern: string;
  regex: boolean;
  matchCase: boolean;
  wholeWord: boolean;
  include: string;
  exclude: string;
}

/** One line with matches; `ranges` are `[start, end)` indices into `text` (UTF-16, i.e. JS string indices). */
export interface LineMatch {
  line: number;
  column: number;
  text: string;
  ranges: [number, number][];
  matches: number;
}

/** Matches of one file; `path` is relative to the project root, `/`-separated. */
export interface FileMatches {
  path: string;
  lines: LineMatch[];
}

export interface SearchSummary {
  files: number;
  searched: number;
  matches: number;
  limitReached: boolean;
  cancelled: boolean;
  durationMs: number;
}

export type UiEvent =
  | { type: "lines"; pane: Pane; lines: Line[] }
  | { type: "clearPane"; pane: Pane }
  | { type: "problem"; problem: Problem }
  | { type: "problemsCleared"; source: ProblemSource }
  | { type: "process"; pane: Pane; running: boolean; code: number | null; killed: boolean; label: string }
  | { type: "editorSession"; running: boolean; external: boolean; connected: boolean; discoveryError: string | null }
  | { type: "alert"; severity: Severity; problemId: number | null; message: string; firstInSession: boolean }
  | { type: "notice"; key: string; detail: string | null; action: string | null }
  /** Project files changed on disk; `rescan`: re-read everything cached. */
  | { type: "filesChanged"; changes: FileChange[]; rescan: boolean }
  /** Text search `id` (chosen by `api.search`'s caller) found matches / ended. */
  | { type: "searchResults"; id: number; files: FileMatches[] }
  | { type: "searchDone"; id: number; summary: SearchSummary };

/** A Ctrl+P result (`fuzzy_query`). */
export interface FuzzyResult {
  /** Relative to the project root, `/`-separated. */
  path: string;
  /** Matched character positions in `path`. */
  indices: number[];
  recent: boolean;
}

export type Action = { kind: "build" } | { kind: "rebuild" } | { kind: "clean" };
export type Outcome = "started" | "liveCoding" | "askLiveCoding" | "blocked" | "focusedEditor";

export interface CleanTarget {
  name: string;
  default_checked: boolean;
  paths: string[];
  bytes: number;
}

export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  subscribe(onBatch: (events: UiEvent[]) => void) {
    const channel = new Channel<UiEvent[]>();
    channel.onmessage = onBatch;
    return invoke<void>("subscribe", { channel });
  },
  resolvePath: (path: string) => invoke<Resolution>("resolve_path", { path }),
  openProject: (file: string, provider: string, folder: string | null) =>
    invoke<OpenedProject>("open_project", { file, provider, folder }),
  /** Returns the layout saved for the folder. */
  openPlainFolder: (root: string) => invoke<Layout>("open_plain_folder", { root }),
  openInNewWindow: (path: string) => invoke<void>("open_in_new_window", { path }),
  closeProject: () => invoke<void>("close_project"),
  setSelection: (selection: Selection, runMode: RunMode | null) =>
    invoke<void>("set_selection", { selection, runMode }),
  build: (action: Action, strategy: string | null = null) => invoke<Outcome>("build", { action, strategy }),
  play: (buildFirst: boolean) => invoke<Outcome>("play", { buildFirst }),
  stop: () => invoke<void>("stop"),
  problems: () => invoke<Problem[]>("problems"),
  clearProblems: (source: ProblemSource) => invoke<void>("clear_problems", { source }),
  setMutedCategories: (categories: string[]) => invoke<void>("set_muted_categories", { categories }),
  setLaunchArgs: (args: string) => invoke<void>("set_launch_args", { args }),
  setLayout: (layout: Layout) => invoke<void>("set_layout", { layout }),
  readTextFile: (path: string) => invoke<{ content: string; truncated: boolean }>("read_text_file", { path }),
  openExternal: (path: string, line: number | null, column: number | null) =>
    invoke<void>("open_external", { path, line, column }),
  /** Lists a folder of the open project (relative, "" = root); starts `filesChanged` events. */
  listFolder: (path: string) => invoke<TreeEntry[]>("files_list_folder", { path }),
  /** Go to file: builds the matching state (walks the project on first use); returns the file count. */
  fuzzyOpen: () => invoke<number>("fuzzy_open"),
  /** Best matches on the relative path; empty query: recently opened files. */
  fuzzyQuery: (query: string) => invoke<FuzzyResult[]>("fuzzy_query", { query }),
  fuzzyClose: () => invoke<void>("fuzzy_close"),
  recordRecentFile: (path: string) => invoke<void>("record_recent_file", { path }),
  /** Starts text search `id`, cancelling the previous one; rejects on an invalid pattern or glob. */
  search: (id: number, query: SearchQuery) => invoke<void>("files_search", { id, query }),
  cancelSearch: () => invoke<void>("files_search_cancel"),
  revealInExplorer: (path: string) => invoke<void>("reveal_in_explorer", { path }),
  setModuleEnabled: (id: string, enabled: boolean) => invoke<ModuleView[]>("set_module_enabled", { id, enabled }),
  setModuleSetting: (id: string, key: string, value: unknown) =>
    invoke<unknown>("set_module_setting", { id, key, value }),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  forgetRecent: (path: string) => invoke<RecentProject[]>("forget_recent", { path }),
  setContextMenu: (enabled: boolean, label: string) => invoke<boolean>("set_context_menu", { enabled, label }),
  unreal: {
    openAsset: (asset: string) => invoke<void>("unreal_open_asset", { asset }),
    liveCoding: () => invoke<Outcome>("unreal_live_coding"),
    focusEditor: () => invoke<boolean>("unreal_focus_editor"),
    regenerate: () => invoke<void>("unreal_regenerate"),
    cleanPlan: () => invoke<CleanTarget[]>("unreal_clean_plan"),
    clean: (names: string[]) => invoke<number>("unreal_clean", { names }),
    enableRemote: () => invoke<void>("unreal_enable_remote"),
  },
};
