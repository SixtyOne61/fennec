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
  fennec-unreal        module `unreal`: engine discovery, UBT commands, log tail,
                       remote execution client, deep clean, project config
  fennec-dotnet        module `dotnet`: sln/slnx/csproj, dotnet CLI commands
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
- **Problems** are deduplicated by source, severity, category and message with numbers stripped, so an error logged every frame is one row with a counter. Alerts fire only for new problems.

## Data on disk

Nothing is written inside projects, except when the user explicitly enables remote execution in a project.

| What | Where |
| --- | --- |
| Settings | `%APPDATA%\Fennec\config\settings.toml` |
| Recent projects, per-project state | `%APPDATA%\Fennec\data\` (OS data dir) |
| Explorer menu | `HKCU\Software\Classes\Directory\shell\Fennec` |
