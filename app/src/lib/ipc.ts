// Typed wrappers around the Rust commands in `src-tauri/src/commands/`.
// The payload and event types are generated from the Rust types into
// `./bindings/` (see `src-tauri/src/bindings.rs`); this file only names them
// for the components and wraps `invoke`.
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Action } from "./bindings/Action";
import type { AiRuntimeEvent } from "./bindings/AiRuntimeEvent";
import type { Bootstrap } from "./bindings/Bootstrap";
import type { CleanTarget } from "./bindings/CleanTarget";
import type { DebugProcess } from "./bindings/DebugProcess";
import type { DebugStack } from "./bindings/DebugStack";
import type { DebugStatus } from "./bindings/DebugStatus";
import type { DebugStepKind } from "./bindings/DebugStepKind";
import type { DebugTarget } from "./bindings/DebugTarget";
import type { DebugVariables } from "./bindings/DebugVariables";
import type { ErrorLocation } from "./bindings/ErrorLocation";
import type { ExplainTarget } from "./bindings/ExplainTarget";
import type { Feature } from "./bindings/Feature";
import type { FileContent } from "./bindings/FileContent";
import type { FuzzyResult } from "./bindings/FuzzyResult";
import type { Goto } from "./bindings/Goto";
import type { SourceAccessStatus } from "./bindings/SourceAccessStatus";
import type { Handoff } from "./bindings/Handoff";
import type { IncludeView } from "./bindings/IncludeView";
import type { IndexDefinitions } from "./bindings/IndexDefinitions";
import type { IndexStatus } from "./bindings/IndexStatus";
import type { IndexSymbolMatch } from "./bindings/IndexSymbolMatch";
import type { InstallStatus } from "./bindings/InstallStatus";
import type { Layout } from "./bindings/Layout";
import type { LocalDeclaration } from "./bindings/LocalDeclaration";
import type { McpInfo } from "./bindings/McpInfo";
import type { ModuleView } from "./bindings/ModuleView";
import type { OpenedProject } from "./bindings/OpenedProject";
import type { Outcome } from "./bindings/Outcome";
import type { OutlineView } from "./bindings/OutlineView";
import type { Problem } from "./bindings/Problem";
import type { ProblemSource } from "./bindings/ProblemSource";
import type { QueryArgs } from "./bindings/QueryArgs";
import type { RecentProject } from "./bindings/RecentProject";
import type { Resolution } from "./bindings/Resolution";
import type { RunMode } from "./bindings/RunMode";
import type { Selection } from "./bindings/Selection";
import type { SemanticHit } from "./bindings/SemanticHit";
import type { SemanticStatus } from "./bindings/SemanticStatus";
import type { Settings } from "./bindings/Settings";
import type { TargetKind } from "./bindings/TargetKind";
import type { TreeEntry } from "./bindings/TreeEntry";
import type { UiEvent } from "./bindings/UiEvent";

export type { Action } from "./bindings/Action";
export type { AgentPreset } from "./bindings/AgentPreset";
export type { Bootstrap } from "./bindings/Bootstrap";
export type { Candidate } from "./bindings/Candidate";
export type { CleanTarget } from "./bindings/CleanTarget";
export type { DebugBreakpoint } from "./bindings/DebugBreakpoint";
export type { DebugEngineKind } from "./bindings/DebugEngineKind";
export type { DebugFileBreakpoints } from "./bindings/DebugFileBreakpoints";
export type { DebugFrame } from "./bindings/DebugFrame";
export type { DebugFrameOrigin } from "./bindings/DebugFrameOrigin";
export type { DebugProcess } from "./bindings/DebugProcess";
export type { DebugLocation } from "./bindings/DebugLocation";
export type { DebugPhase } from "./bindings/DebugPhase";
export type { DebugStack } from "./bindings/DebugStack";
export type { DebugStatus } from "./bindings/DebugStatus";
export type { DebugStepKind } from "./bindings/DebugStepKind";
export type { DebugTarget } from "./bindings/DebugTarget";
export type { DebugUnavailable } from "./bindings/DebugUnavailable";
export type { DebugVariable } from "./bindings/DebugVariable";
export type { DebugVariables } from "./bindings/DebugVariables";
export type { Diagnostic } from "./bindings/Diagnostic";
export type { EditorPreset } from "./bindings/EditorPreset";
export type { ErrorLocation } from "./bindings/ErrorLocation";
export type { ExplainEvent } from "./bindings/ExplainEvent";
export type { ExplainTarget } from "./bindings/ExplainTarget";
export type { FileMatches } from "./bindings/FileMatches";
export type { FuzzyResult } from "./bindings/FuzzyResult";
export type { Handoff } from "./bindings/Handoff";
export type { IndexDefinitions } from "./bindings/IndexDefinitions";
export type { IndexStatus } from "./bindings/IndexStatus";
export type { IndexSymbol } from "./bindings/IndexSymbol";
export type { IndexSymbolMatch } from "./bindings/IndexSymbolMatch";
export type { Layout } from "./bindings/Layout";
export type { Line } from "./bindings/Line";
export type { LineMatch } from "./bindings/LineMatch";
export type { Location } from "./bindings/Location";
export type { McpInfo } from "./bindings/McpInfo";
export type { ModuleView } from "./bindings/ModuleView";
export type { OpenedProject } from "./bindings/OpenedProject";
export type { Outcome } from "./bindings/Outcome";
export type { Pane } from "./bindings/Pane";
export type { Problem } from "./bindings/Problem";
export type { ProblemSource } from "./bindings/ProblemSource";
export type { ProjectInfo } from "./bindings/ProjectInfo";
export type { RecentProject } from "./bindings/RecentProject";
export type { Resolution } from "./bindings/Resolution";
export type { RunMode } from "./bindings/RunMode";
export type { SearchSummary } from "./bindings/SearchSummary";
export type { Selection } from "./bindings/Selection";
export type { SemanticHit } from "./bindings/SemanticHit";
export type { SemanticStatus } from "./bindings/SemanticStatus";
export type { SettingKind } from "./bindings/SettingKind";
export type { Settings } from "./bindings/Settings";
export type { Severity } from "./bindings/Severity";
export type { SymbolKind } from "./bindings/SymbolKind";
export type { TargetInfo } from "./bindings/TargetInfo";
export type { UiEvent } from "./bindings/UiEvent";

// Names the components used before the types were generated.
/** A file position asked from the command line; `line` and `column` start at 1. */
export type FileGoto = Goto;
export type { SourceAccessStatus };
/** Text search query (`search.rs`). Globs: `.gitignore` syntax, comma-separated. */
export type SearchQuery = QueryArgs;
/** An option of the `ai` module that needs downloaded files. */
export type AiFeature = Feature;
/** Install state of the `ai` module (`ai_install_status`, `ai-install` events). */
export type AiInstallStatus = InstallStatus;
/** State of an AI server (`ai_runtime_status`, `ai-runtime` events). */
export type AiRuntimeState = AiRuntimeEvent;
export type ExplainKind = TargetKind;
/** A line of the project that includes a file; `path` is relative to the project root. */
export type IncludeRef = IncludeView;
/** A row of a file outline. */
export type OutlineRow = OutlineView;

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
  /** The files the command line asked this window to show, once each. */
  takeGotos: () => invoke<Goto[]>("take_gotos"),
  readTextFile: (path: string) => invoke<FileContent>("read_text_file", { path }),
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
    invoke<LocalDeclaration | null>("index_local_declaration", { file, name, line, column }),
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
  /** Writes the settings to share (nothing tied to this machine) to `path`. */
  exportSettings: (path: string) => invoke<void>("export_settings", { path }),
  /** Checks a shared settings file; returns the custom commands it brings. */
  importSettingsCommands: (path: string) => invoke<string[]>("import_settings_commands", { path }),
  /** Applies it, then every window gets `settings-imported`; returns the copy of the previous settings. */
  importSettings: (path: string) => invoke<string | null>("import_settings", { path }),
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
    /** Whether the editor opens code in Fennec, for the project's engine. */
    sourceAccess: () => invoke<SourceAccessStatus>("unreal_source_access"),
    /** Builds the engine plugin (Build pane), then installs and chooses it. */
    installSourceAccess: () => invoke<void>("unreal_install_source_access"),
    removeSourceAccess: () => invoke<void>("unreal_remove_source_access"),
  },
  /** Module `debug` (only called while it is on). */
  debug: {
    status: () => invoke<DebugStatus>("debug_status"),
    start: (target: DebugTarget) => invoke<void>("debug_start", { target }),
    /** Debug (Alt+F5): build like Play, then the editor under the debugger. */
    play: () => invoke<Outcome>("debug_play"),
    /** "Attach to process…": the user's processes, the project's and the editors first. */
    processes: () => invoke<DebugProcess[]>("debug_processes"),
    /** Attaches to `pid`; Stop then detaches (the process is never killed). */
    attach: (pid: number) => invoke<void>("debug_attach", { pid }),
    /** "Don't show again for this engine" (`engine`: the notice's build key). */
    symbolsNoticeOff: (engine: string) => invoke<void>("debug_symbols_notice_off", { engine }),
    stop: () => invoke<void>("debug_stop"),
    setBreakpoints: (path: string, lines: number[]) => invoke<void>("debug_set_breakpoints", { path, lines }),
    clearBreakpoints: () => invoke<void>("debug_clear_breakpoints"),
    /** Continue (F5 while paused). */
    continue: () => invoke<void>("debug_continue"),
    /** Pause (Ctrl+Alt+Pause) while the debuggee runs. */
    pause: () => invoke<void>("debug_pause"),
    /** Step over / into / out while paused. */
    step: (kind: DebugStepKind) => invoke<void>("debug_step", { kind }),
    /** "Load more" of the call stack: frames from `start` of the stop `stop`. */
    stack: (stop: number, start: number) => invoke<DebugStack>("debug_stack", { stop, start }),
    /** The first page of the locals of a frame (`frame`: its id) of the stop `stop`. */
    locals: (stop: number, frame: number) => invoke<DebugVariables>("debug_locals", { stop, frame }),
    /** A page of the children of a value from `start` (expanding it, "Load more"). */
    variables: (stop: number, reference: number, start: number) =>
      invoke<DebugVariables>("debug_variables", { stop, reference, start }),
  },
};
