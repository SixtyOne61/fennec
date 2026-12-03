# Architecture

Fennec is a Rust workspace plus a thin Tauri 2 shell with a Svelte 5 UI ([ADR-0001](adr/0001-tauri-and-svelte.md)).

```
crates/
  fennec-diagnostics   compiler + Unreal log parsers, ProblemStore (dedup)      leaf crate
  fennec-core          Module system, ProjectProvider trait, "open this path"
  fennec-runner        spawn CommandSpec, stream lines, kill the process tree
  fennec-settings      settings.toml, recent projects, per-project state
  fennec-files         exclusions, folder listing, project watcher, fuzzy file list,
                       text search
  fennec-index         module `index`: Unreal macro masking, tree-sitter C++ and C# parsing,
                       SQLite symbol cache, definitions, includes, Ctrl+T, outline
  fennec-unreal        module `unreal`: engine discovery, UBT commands, log tail,
                       remote execution client, deep clean, project config
  fennec-dotnet        module `dotnet`: sln/slnx/csproj, dotnet CLI commands
  fennec-ai            module `ai`: pinned downloads, llama-server processes, chunks,
                       int8 vector store, embedding pipeline, semantic search
app/
  src-tauri            Tauri shell: one Session per window, IPC commands, event bus
  src                  Svelte UI; modules/unreal is loaded only for Unreal projects
```

## Key ideas

- **Providers describe, the core runs.** `Project::command(action, selection)` returns a `CommandSpec` (program, args, env, cwd, output format, log file). The Unreal and .NET logic is therefore tested without any toolchain; `fennec-runner` is the only place that starts processes.
- **Modules** ([ADR-0002](adr/0002-feature-modules.md)). Each module has a manifest, a settings schema the UI turns into a form, and contributes providers. Disabled modules contribute nothing and their UI code is never loaded.
- **Logs from files, not stdout** ([ADR-0003](adr/0003-tail-unreal-log-file.md)). The editor log is polled (4 Hz) and read through an open handle (directory metadata lags on Windows). New sessions are detected by truncation, creation time or the first line changing (NTFS tunneling keeps creation times).
- **Talking to the editor** ([ADR-0004](adr/0004-python-remote-execution.md)): Python remote execution, enabled on the command line for editors Fennec launches.
- **Batched IPC.** Each window has an `EventBus` that flushes every 50 ms over a Tauri channel, merging console lines and problem updates. The console keeps lines in a non-reactive buffer (50k per pane) and renders only visible rows.
- **Project files** (`fennec-files`, phase 2). One `ProjectFiles` per open project, nothing read until used: the tree lists one folder at a time from directory metadata, the fuzzy file list is walked on first use and stored as a folder tree (each name once), and one recursive watcher (`notify`, ReadDirectoryChangesW) starts with the first user, drops events in excluded folders, debounces 200 ms and turns buffer overflows into a rescan. One `Exclusions` type answers for the tree, the fuzzy list and text search (`ignore` walker). Text search keeps nothing: each query walks the disk in parallel, reads files up to 2 MB (binary extensions skipped unread), runs one `regex` pass per file and streams matches per file over the event bus, tagged with an id chosen by the window; a new query cancels the last. OneDrive placeholders not stored locally are never opened. Each window's `Session` creates the `ProjectFiles` of the project (or plain folder) it opens and closes it with it; once a feature lists files (`files_list_folder`), watch events reach the UI as batched `filesChanged` events. Go to file (Ctrl+P) matches in Rust with `nucleo-matcher`: a `FuzzyPicker` snapshot of the fuzzy list is held by the `Session` while the picker is open and dropped when it closes.
- **Symbol index** (`fennec-index`, phase 2b, module `index`, on by default). Unreal macros are replaced by spaces of the same length ([ADR-0007](adr/0007-mask-unreal-macros.md)), then tree-sitter parses the text ([ADR-0005](adr/0005-tree-sitter-not-clangd.md)) and a walk of the tree records classes, structs, enums, functions, members, typedefs, macros and `#include` lines. `*.cs` files go through the tree-sitter C# grammar instead (phase 2c): no masking, no includes, scopes joined with `.`, plus interfaces and properties; the project index parses by file extension, the engine headers stay C++. One `Index` per project: a coordinator thread takes `Sync`, `Changes` (from the same watcher as the file list), `Rebuild` and `Close` commands in batches, workers parse files in parallel (2 by default, below-normal priority) and one writer commits them to SQLite in batches, so lookups see partial results while indexing. The cache lives in `%LOCALAPPDATA%\Fennec\index\<hash of the project path>.db` ([ADR-0006](adr/0006-sqlite-index-cache.md)), is compared by file date and size on open (nothing parsed when up to date) and is deleted and rebuilt when it cannot be read or its schema is older. It pauses while a build runs. Resolution is heuristic: an `#include` matches by path suffix (same folder, then same module, then the shortest path), and go to definition ranks the candidates by written scope, same file, included files, project before engine, definitions before declarations, and jumps only when one clearly wins. With the `engine_headers` setting on, a second `Index` covers the `Public/` and `Classes/` folders of the engine into `engine-<hash of the folder>-<hash of the build>.db`, built once and then frozen (a `complete` marker in the database, no watcher, rebuilt when `Build.version` changes, shared by the windows that use the same engine); the project index consults it after its own symbols. Ctrl+T keeps a `nucleo` snapshot of the qualified names in the `Session` while the picker is open, like Ctrl+P.
- **Local AI** (`fennec-ai`, phase 3, module `ai`, off by default). Enabling the module (with its "Semantic search" option, checked by default) is the consent to download a pinned llama.cpp server (Vulkan build) and the embedding model (embeddinggemma-2, Q8), about 350 MB, checked by SHA-256, resumed after a failure, into `%LOCALAPPDATA%\Fennec\ai`; unchecking an option or disabling the module deletes what is no longer needed (`Installer`, one worker thread only while it works). Inference runs in **`llama-server` child processes** ([ADR-0008](adr/0008-local-llama-server-process.md)), one per role, started on the first request by `ModelServer` through `fennec-runner` (killed with Fennec): `127.0.0.1`, a free port, a random API key passed in a file, `--fit on` with the VRAM margin setting (the server places the model in the free video memory and leaves the rest on the CPU), and killed after the idle delay (5 min by default), which gives back all its RAM and VRAM. Fennec itself loads no model and links no inference library.
  - **Semantic search**. `chunks` turns each file into chunks: from the index symbols (with their end lines) for code, windows of lines for text files. `EmbeddingPipeline` (one worker thread per project, per window `Session`) keeps the project's vectors in step: the first pass runs only when the user asks ("Prepare semantic search"), then the store is marked prepared and the pipeline compares the files with the store by text hash on project open, on a watcher rescan and for the files the watcher reports, embedding only what changed (requests of 32 inputs, split when the server refuses one, a refused chunk shortened). It waits for the index to be up to date and pauses while a build or a Play launched by Fennec runs; cancel stops after the current batch. Vectors are int8 in a SQLite file per project, `ai\vectors\<hash of the project path>.db`, in blocks of 1,024 per row ([ADR-0009](adr/0009-int8-vectors-in-sqlite.md)); a query is embedded and every block scanned from disk, keeping the 50 best (no vector kept in memory). The Search view switches between Text and Semantic; progress shows in the status bar.
- **Problems** are deduplicated by source, severity, category and message with numbers stripped, so an error logged every frame is one row with a counter. Alerts fire only for new problems.

## Data on disk

Nothing is written inside projects, except when the user explicitly enables remote execution in a project.

| What | Where |
| --- | --- |
| Settings | `%APPDATA%\Fennec\config\settings.toml` |
| Recent projects, per-project state | `%APPDATA%\Fennec\data\` (OS data dir) |
| Explorer menu | `HKCU\Software\Classes\Directory\shell\Fennec` |
| Local AI (`ai` module): server, models, vectors | `%LOCALAPPDATA%\Fennec\ai\` (`bin\`, `models\`, `vectors\`, `run\`), deleted with the module |
