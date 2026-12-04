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
  /** Search view mode, `text` or `semantic` (absent in old state files). */
  searchMode?: string | null;
  /** AI side panel (absent in old state files). */
  aiPanelOpen?: boolean | null;
  aiPanelWidth?: number | null;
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
  /** `hidden`: kept and validated, not shown (a feature not shipped yet). */
  schema: { key: string; kind: SettingKind; hidden?: boolean }[];
  values: Record<string, unknown>;
}

export type EditorPreset = "vscode" | "rider" | "visualstudio" | "notepadplusplus" | "sublime" | "custom";

/** External agent of the hand-off: Claude Code, Codex CLI or a command template. */
export type AgentPreset = "none" | "claude" | "codex" | "custom";

/** Where an error is, for the `{file}` and `{line}` of an agent command. */
export interface ErrorLocation {
  file: string;
  line: number;
}

/** What `agent_handoff` opened. */
export interface Handoff {
  /** The agent's program, by name. */
  agent: string;
  /** In Windows Terminal (else a new console window). */
  windowsTerminal: boolean;
}

export interface Settings {
  general: {
    language: "auto" | "en" | "fr";
    theme: "auto" | "light" | "dark";
    accent: "blue" | "klein" | "teal" | "indigo";
    external_editor: { preset: EditorPreset; command: string };
    context_menu: boolean;
    /** Serve the read-only MCP pipe to `fennec mcp` (off by default). */
    mcp: boolean;
    /** "Ask the external agent" (`none` by default: no button). */
    external_agent: { preset: AgentPreset; command: string };
  };
  notifications: { toast: boolean; os: boolean; os_min_severity: "error" | "warning" };
  /** Exclusions (`.gitignore` syntax, relative to the project root). */
  files: { exclude: string[]; fuzzy_exclude: string[] };
  keybindings: Record<string, string>;
  modules: Record<string, Record<string, unknown>>;
}

export interface McpInfo {
  command: string;
  serving: boolean;
  error: string | null;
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
  /** A file to show once `pendingPath` is open (`fennec <file>:<line>`). */
  pendingGoto: FileGoto | null;
  contextMenu: boolean;
}

/** A file position asked from the command line; `line` and `column` start at 1. */
export interface FileGoto {
  path: string;
  line: number | null;
  column: number | null;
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
  /** Also search the engine's public headers (only when they are indexed). */
  includeEngine?: boolean;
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

/** An option of the `ai` module that needs downloaded files. */
export type AiFeature = "semantic_search" | "explanations";

/** Install state of the `ai` module (`ai_install_status`, `ai-install` events). */
export interface AiInstallStatus {
  features: { feature: AiFeature; wanted: boolean; ready: boolean; frees: number; toDownload: number }[];
  progress: { asset: string; done: number; total: number; step: "download" | "verify" | "extract" } | null;
  error: string | null;
  pendingDeletes: number;
}

/** State of an AI server (`ai-runtime` events). */
export type AiRuntimeState =
  | { role: "embeddings" | "llm"; state: "stopped" | "loading" | "ready" }
  | { role: "embeddings" | "llm"; state: "failed"; reason: string };

/**
 * What to explain (`explain`): the definition at `line` (from 1) of a file, a
 * whole file, whole lines `startLine..=endLine` of a file (the viewer's
 * selection), an error as text, or a question about the project (answered
 * from the chunks semantic search ranks best for it). `file`: relative to the project, or
 * `Engine/...` for an engine header (while the engine headers are attached).
 */
export type ExplainTarget =
  | { kind: "symbol"; file: string; line: number }
  | { kind: "file"; file: string }
  | { kind: "selection"; file: string; startLine: number; endLine: number }
  | { kind: "error"; message: string }
  | { kind: "question"; text: string };

export type ExplainKind = ExplainTarget["kind"];

/**
 * An `ai-explain` event: the answer of `explain`, tagged with the `id` the
 * window gave (ignore the events of an older id).
 *
 * `error.code`: `explanationsOff` (offer "Download the explanation model"),
 * `notInstalled` (the model is still downloading), `noContext` (nothing to
 * explain there), `invalidEndpoint`, `failed`.
 */
export type ExplainEvent =
  /** `engineRoot`: where cited `Engine/...` paths are, while the engine headers are attached. */
  | { event: "started"; id: number; kind: ExplainKind; title: string; truncated: boolean; engineRoot: string | null }
  | { event: "token"; id: number; text: string }
  | { event: "done"; id: number }
  | { event: "cancelled"; id: number }
  | {
      event: "error";
      id: number;
      code: "explanationsOff" | "notInstalled" | "noContext" | "invalidEndpoint" | "failed";
      message: string;
    };

/** Progress of the symbol index (`index_status`, `indexStatus` events). */
export interface IndexStatus {
  state: "indexing" | "paused" | "ready";
  /** Files parsed in the current run, out of `total` (0 while scanning). */
  done: number;
  total: number;
  /** In the database; counted when ready. */
  files: number;
  symbols: number;
  /** The engine headers, while they are on (same fields; no `engine`). */
  engine?: IndexStatus | null;
}

/** Semantic search vectors of the project (`semantic_status`, `semanticStatus` events). */
export interface SemanticStatus {
  state: "notPrepared" | "waiting" | "running" | "paused" | "needsModel" | "ready" | "failed";
  /** A first pass completed once: updates then run by themselves. */
  prepared: boolean;
  /** Chunks embedded in the current run, out of `total` (0 while comparing). */
  done: number;
  total: number;
  /** Seconds left, once the rate is known. */
  etaSeconds?: number;
  /** Chunks stored. */
  chunks: number;
  error?: string;
}

/** A semantic search result (`semantic_search`), best first. */
export interface SemanticHit {
  /** Relative to the project root, `/`-separated. */
  file: string;
  /** First line of the chunk, 1-based. */
  line: number;
  endLine: number;
  /** Qualified name, or the file name for a window of a text file. */
  name: string;
  /** A symbol kind, or `window`. */
  kind: string;
  score: number;
  /** A few lines from the start of the chunk. */
  excerpt: string[];
}

export type SymbolKind =
  | "class"
  | "struct"
  | "union"
  | "enum"
  | "enum_value"
  | "namespace"
  | "function"
  | "method"
  | "field"
  | "interface"
  | "property"
  | "typedef"
  | "macro";

/** A symbol of the index. `path` is relative to the project root, `/`-separated; `column` counts from 0. */
export interface IndexSymbol {
  /** Relative to the project root (to the engine root when `engine`). */
  path: string;
  /** The same, absolute: what to open. */
  absolute: string;
  name: string;
  qualifiedName: string;
  kind: SymbolKind;
  container: string;
  line: number;
  column: number;
  isDefinition: boolean;
  /** From the engine's headers rather than the project. */
  engine: boolean;
}

export interface IndexDefinitions {
  /** Best first. */
  candidates: IndexSymbol[];
  /** Jump to the first one without asking. */
  decisive: boolean;
}

/** A line of the project that includes a file; `path` is relative to the project root. */
export interface IncludeRef {
  path: string;
  line: number;
  /** The include as written. */
  include: string;
}

/** A Ctrl+T result; `indices` are matched character positions in `symbol.qualifiedName`. */
export interface IndexSymbolMatch {
  symbol: IndexSymbol;
  indices: number[];
}

/** A row of a file outline. */
export interface OutlineRow {
  /** Name without the scopes that `depth` shows. */
  label: string;
  kind: SymbolKind;
  line: number;
  /** Counts from 0. */
  column: number;
  depth: number;
  isDefinition: boolean;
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
  | { type: "searchDone"; id: number; summary: SearchSummary }
  /** `null`: the `index` module is off or no project is open. */
  | { type: "indexStatus"; status: IndexStatus | null }
  /** `null`: semantic search is off (no index, or its `ai` option unchecked) or no project is open. */
  | { type: "semanticStatus"; status: SemanticStatus | null };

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
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  /** `null` when the `index` module is off. */
  indexStatus: () => invoke<IndexStatus | null>("index_status"),
  indexRebuild: () => invoke<void>("index_rebuild"),
  /** `null` when semantic search is off. */
  semanticStatus: () => invoke<SemanticStatus | null>("semantic_status"),
  /** The 50 closest chunks, best first; rejects with the runtime error. */
  semanticSearch: (query: string) => invoke<SemanticHit[]>("semantic_search", { query }),
  semanticPrepare: () => invoke<void>("semantic_prepare"),
  semanticRebuild: () => invoke<void>("semantic_rebuild"),
  semanticCancel: () => invoke<void>("semantic_cancel"),
  /** Where `name` used in `file` (absolute) may be defined; `qualifier` is the scope written before it. `null`: index off. */
  indexDefinitions: (file: string, name: string, qualifier: string) =>
    invoke<IndexDefinitions | null>("index_definitions", { file, name, qualifier }),
  /** Where the local variable or parameter `name` used at `line` (from 1) / `column` of `file` is declared; `null`: not a local. */
  indexLocalDeclaration: (file: string, name: string, line: number, column: number) =>
    invoke<{ line: number; column: number } | null>("index_local_declaration", { file, name, line, column }),
  /** Go to symbol: builds the matching state; returns the number of symbols. */
  indexSymbolsOpen: () => invoke<number>("index_symbols_open"),
  indexSymbolsQuery: (query: string) => invoke<IndexSymbolMatch[]>("index_symbols_query", { query }),
  indexSymbolsClose: () => invoke<void>("index_symbols_close"),
  /** Symbols of `file` in file order; `null`: index off. */
  indexOutline: (file: string) => invoke<OutlineRow[] | null>("index_outline", { file }),
  /** Header/source toggle: the other files that go with `file` (relative paths, best first). */
  indexCounterparts: (file: string) => invoke<string[]>("index_counterparts", { file }),
  /** The `#include` lines that mean `file`; `null`: index off. */
  indexWhoIncludes: (file: string) => invoke<IncludeRef[] | null>("index_who_includes", { file }),
  /** The project file an `#include` in `file` means (relative path). */
  indexResolveInclude: (file: string, include: string) =>
    invoke<string | null>("index_resolve_include", { file, include }),
  setModuleEnabled: (id: string, enabled: boolean) => invoke<ModuleView[]>("set_module_enabled", { id, enabled }),
  setModuleSetting: (id: string, key: string, value: unknown) =>
    invoke<unknown>("set_module_setting", { id, key, value }),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  forgetRecent: (path: string) => invoke<RecentProject[]>("forget_recent", { path }),
  setContextMenu: (enabled: boolean, label: string) => invoke<boolean>("set_context_menu", { enabled, label }),
  /** The `claude mcp add` command for this exe, and whether the MCP pipe is served. */
  mcpInfo: () => invoke<McpInfo>("mcp_info"),
  ai: {
    installStatus: () => invoke<AiInstallStatus>("ai_install_status"),
    download: () => invoke<void>("ai_download"),
    cancelDownload: () => invoke<void>("ai_cancel_download"),
    /** Whether the model is in memory now (later changes: `ai-runtime` events). */
    runtimeStatus: () => invoke<AiRuntimeState>("ai_runtime_status"),
    /** Kills the llama-server processes Fennec started (frees RAM and VRAM). */
    stopServers: () => invoke<void>("ai_stop_servers"),
    /** Explains `target` in `lang` (`fr` or `en`); the answer streams as `ai-explain` events. A new request cancels the one before it. */
    explain: (id: number, target: ExplainTarget, lang: string) => invoke<void>("explain", { id, target, lang }),
    /** Stops the answer being generated. */
    explainCancel: () => invoke<void>("explain_cancel"),
  },
  agent: {
    /** The context of `target` as Markdown (header, then the context the model would see). */
    context: (target: ExplainTarget) => invoke<string>("agent_context", { target }),
    /** Writes the context to a file and opens the configured agent on it in a new terminal. */
    handoff: (target: ExplainTarget, location: ErrorLocation | null) => invoke<Handoff>("agent_handoff", { target, location }),
  },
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
