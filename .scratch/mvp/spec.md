# Spec: Fennec MVP (Phase 1)

Status: done

Fennec is a lightweight launcher for Unreal Engine and .NET projects: build, run, stop, and watch logs and errors, without a multi-GB IDE. This spec covers Phase 1 only (no index, no AI). Decisions were settled in a grilling session on 2026-12-01.

## Goals

- Primary user: the author, daily, on Unreal Engine 5.7 (custom installed build) and .NET. Open source from day one, public polish later.
- Idle RAM < 150 MB measured over the **whole process tree** (including WebView2 children). Cold start < 1 s.
- Errors are impossible to miss.

## Non-goals (Phase 1)

- Linux and macOS: dropped on 2026-12-01 (Windows only; may return later at very low priority). Existing `cfg(unix)` code paths are kept but untested.
- No debugger (breakpoints, stepping). Ever, until after Phase 3. (lifted on 2026-12-10, see `.scratch/debugger/`)
- No code editing (read-only viewer only).
- No file index, symbol navigation, fuzzy file search (Phase 2), no AI (Phase 3).
- No past editor log sessions: only the current session is shown.
- No file association for `.uproject`.

## Stack

Tauri 2, Rust workspace, Svelte 5 + TypeScript + Vite, CodeMirror 6 (lazy-loaded). License `MIT OR Apache-2.0`. Repo `SixtyOne61/fennec` (private at first).

## Modules

- Core (not a module, always on): project opening, process runner, console, Problems panel, settings, i18n, keybindings.
- Every feature module has a manifest (id, name, description, default_enabled, dependencies, settings schema) and can be toggled in Settings. A disabled module allocates nothing; its frontend code is not loaded.
- Phase 1 modules: `unreal`, `dotnet`, `external-editor`. `unreal` does **not** depend on `dotnet` (UBT uses the engine's bundled .NET). Both can be active together.

## Opening a project

- Welcome screen: recent projects, drag & drop, "Open..." (file or folder). CLI: `fennec <path>`.
- Folder as project:
  1. `.uproject` at root wins (even with a `.sln` next to it).
  2. Several candidates: picker, choice remembered.
  3. Nothing at root: search up to 2 levels deep and propose matches.
  4. Still nothing: "plain folder" mode (no build actions).
- Windows Explorer context menu "Open with Fennec" on folders and folder background (classic menu, HKCU, no admin). Installer checkbox (default on) + toggle in Settings; removed on uninstall.
- One window per project.

## Build & run

- Toolbar: project, configuration, platform, target, Build, Play, Stop.
- Unreal: configurations Debug/DebugGame/Development/Shipping; targets parsed from `Source/*.Target.cs`; engine located via `EngineAssociation` -> HKCU `Builds` (name or GUID) -> HKLM `EpicGames\Unreal Engine\<ver>` -> `LauncherInstalled.dat` -> `Install.ini` (Linux/macOS). Actions call `Build.bat` / `Rebuild.bat` / `Clean.bat`; Play launches `UnrealEditor.exe <uproject>` (editor) or with `-game`.
- .NET: `dotnet build|run|clean -c <cfg> --tl:off -p:GenerateFullPaths=true`; for a `.sln`, pick the startup project among executable projects.
- Env for tool processes: `VSLANG=1033`, `DOTNET_CLI_UI_LANGUAGE=en` (stable English diagnostics).
- Play = incremental build, then launch on success. Run without build = separate command.
- Stop kills the whole process tree (Windows Job Object; Unix process group). Stop only affects processes Fennec launched; disabled with a tooltip for external sessions.
- Build while the project's editor is running with Live Coding: trigger Live Coding instead (setting: `live_coding` | `ask` | `fail`). If the editor is unreachable, fail with a clear message and a "Focus editor" button.

## Default keybindings (VS scheme, all configurable)

F5 Play · Ctrl+F5 Run without build · Shift+F5 Stop · Ctrl+Shift+B Build · Ctrl+Shift+P Command palette.

## Logs

- Build output and run output (stdout/stderr) stream to the console, batched (~50 ms) through Tauri channels; console is virtualized.
- Unreal editor log: tail `<Project>/Saved/Logs/<Project>.log`. Detect a new session (file truncated/recreated). If an editor session is already running when Fennec opens, replay the current log from the start. Sessions started outside Fennec are followed automatically, with a status bar indicator.
- Editor log filters: verbosity level, category (auto-built list, muted categories remembered per project), text search, auto-scroll that pauses when the user scrolls up.

## Error reporting

- Severity: Crash/Assert > Error > Warning > Info. Ensure/assert call stacks are folded into one expandable item. Editor crash (process gone + CrashReportClient) always alerts.
- Signals (each configurable): badge counters (status bar, Problems tab); colored console lines; non-blocking toast on the first error of a session with "Show"; OS notification + taskbar badge when the window is unfocused (default: Error and above only).
- Deduplication in Problems: same category + level + message normalized (numbers, addresses stripped) -> one row with count and last-seen time; toast/notification only on first occurrence. Console keeps raw lines.
- One Problems panel, columns include Source (Build / Editor / Run), filterable by source and level. Build problems cleared on new build; editor problems cleared on new session.
- Parsers: MSVC, clang, MSBuild/dotnet, Unreal log lines. Tested with captured fixtures.
- Click on a problem with a file: open in the built-in read-only viewer at the line (button "Open in external editor"). Asset paths (`/Game/...`) are highlighted, copyable, and openable in the editor through the `unreal` module.

## Unreal module features

1. Open an asset in the running editor.
2. Trigger Live Coding (`LiveCoding.Compile`).
3. Regenerate project files.
4. Deep clean: `Binaries/`, `Intermediate/` checked; `DerivedDataCache/`, `Saved/` optional; shows sizes; refuses while the editor runs.
5. Bring the editor to front.

1-2 talk to the editor via Python Remote Execution (see ADR-0004). Fennec detects whether it is enabled and offers to enable it after confirmation. Fallback when unreachable: copy the path.

## UI

Compact top toolbar; center: welcome screen or file viewer; bottom panel tabs: Build output, Editor log, Problems; status bar; command palette. Sober, dense, Zed/Linear-inspired. Light/dark from OS. UI in English and French (follows OS language).

## Release & CI

- CI on PRs: Windows only — fmt, clippy, tests, svelte-check, vitest, build.
- Conventional Commits, release-please -> CHANGELOG + tag; tag -> tauri-action builds the NSIS installer, `SHA256SUMS.txt`, signed updater manifest.
- v0.1 unsigned (SmartScreen warning documented); updater signed with minisign. SignPath later.
- `scripts/measure-perf.ps1` measures idle RAM (whole tree) and startup time; results recorded in `docs/performance.md`.

## Test projects (author's machine)

`Bastion`, `Sandbox`, `SpaceL` in `C:\Users\olivi\OneDrive\Desktop\Projects`, engine `Powerz_UE5.7` (installed build 5.7.4).
