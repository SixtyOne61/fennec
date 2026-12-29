<p align="center">
  <img src="app/src-tauri/icons/128x128@2x.png" width="96" alt="Fennec logo" />
</p>

<h1 align="center">Fennec</h1>

<p align="center">
  A light, Unreal-oriented code IDE for the coding agent you already use, with an optional debugger. Also for <b>.NET</b> projects.
</p>

---

Fennec does the part of an IDE you use all day when you code elsewhere: build, run, stop, watch the logs, jump to the error, and find the code you need. When you need to, it also debugs your Unreal C++ code: breakpoints, stepping, the call stack and the locals, without opening Visual Studio or Rider. It does not write code. Keep your own agent (Claude Code or another) and your editor alongside it.

It stays light: **88.8 to 105.2 MB of RAM at idle for the whole app** (WebView2 included) with an Unreal project open and indexed, and about 0.26 s to start. See [Performance](#performance). The debugger is a module, off by default; turned on, it costs nothing until you start a debug session: its engine runs in a separate process that exists only during the session.

**On AI:** Fennec uses only a small local model, which explains code, files and errors and finds code by meaning. Nothing leaves your machine, and Fennec embeds no coding agent: it never calls a cloud API and works without the AI module.

## Features

### Build, run and logs

- **Open anything**: a `.uproject`, `.sln`, `.slnx`, `.csproj`, or just a folder (Fennec finds the project). Recent projects, drag and drop, `fennec <path>`, `fennec <file>:<line>[:<column>]` (or `--line <n>`) to open a file at a line in the running window (`--project <path>` to choose the project that shows it), and **"Open with Fennec"** in the Windows Explorer folder menu.
- **Build / Rebuild / Clean / Play / Stop** with configuration, platform and target selectors.
  - Unreal: UnrealBuildTool through `Build.bat`, editor or `-game`, engine found from the `.uproject` (launcher installs, source and custom installed builds).
  - .NET: `dotnet build / run / clean`, startup project picked among executables.
  - **Play** builds first, then launches. **Stop** kills the whole process tree (and never touches sessions you started elsewhere).
- **Unreal editor log, live**: follows `Saved/Logs/<Project>.log`, even for editor sessions started outside Fennec. Filter by level, mute noisy categories (remembered per project), search, auto-scroll that pauses when you scroll up.
- **Errors you cannot miss**: badges, colored lines, a toast on the first error of a session, and a system notification when Fennec is in the background. Crashes, asserts and ensures are their own level, with the call stack folded into one item. Errors repeated every frame are grouped with a counter.
- **Problems panel** for build, editor and run problems (MSVC, clang, MSBuild/dotnet, Unreal Header Tool, Unreal logs). Click to open the file at the line in a built-in viewer, or in your editor (VS Code, Rider, Visual Studio, Notepad++, Sublime, custom).
- **Talks to the running Unreal editor** (Python remote execution, enabled automatically on editors Fennec launches): open an asset from a log line, trigger a **Live Coding** compile (also used instead of a build when the editor is open), bring the editor to front. Plus regenerate project files and a deep clean that shows folder sizes first.
- **The Unreal editor's source code editor** (Unreal Engine 5): Settings > Modules > "Use Fennec in the Unreal editor" builds a small plugin for your engine, installs it and selects Fennec, so that double-clicking a C++ class or function opens it in Fennec at its line. "Remove" puts the previous editor back.

### Navigate the code

- **Files**: a tree of the project folders, Go to file (Ctrl+P) with fuzzy matching, and project-wide text search.
- **Symbols, C++ and C#**: a symbol index built in the background and cached on disk. Go to definition (F12 or Ctrl+click), go to symbol (Ctrl+T), file outline (Ctrl+Shift+O), who includes this file, header/source toggle (Alt+O), find usages (Shift+F12, a whole-word text search). `.cs` files are indexed too, `*.Build.cs` and `*.Target.cs` included. The engine headers can be indexed as well, once per engine build.
- **Viewer**: a read-only code viewer with tabs, back and forward history, a find bar (Ctrl+F) with case, whole word and regular expression, and "open in external editor".

### Debug (optional, off by default)

Unreal C++ projects, on Windows. Turn on Settings > Modules > "Debugger": nothing is downloaded or started until you click Debug. The engine is DbgEng, the one WinDbg uses, which ships with Windows; it runs in `fennec.exe debug-host`, a process that lives only for the session (see [ADR-0012](docs/adr/0012-dbgeng-debug-host.md)).

- **Breakpoints** in the viewer gutter or with F9, saved per project; the viewer stays read-only. A filled dot is bound, a hollow one is not yet (no session, or its module is not loaded yet).
- **Debug** (Alt+F5, the bug button beside Play): builds like Play, then starts the editor under the debugger. The editor log, Problems and Live Coding work as for Play. F5 stays Play without a debugger. With `Development` selected, a hint offers to switch to `DebugGame` (variables of your code may be optimized away otherwise).
- **Stepping**: Continue (F5 while paused), Step over (F10), Step into (F11), Step out (Shift+F11), Pause (Ctrl+Alt+Pause), Stop (Shift+F5). At a breakpoint, an ensure or a crash, Fennec comes to the front and the viewer shows the line. Stopping at ensures can be turned off.
- **Call stack and locals** in the Debug panel: click a frame to see its line and its variables, expandable, shown through the engine's `Unreal.natvis`, your project's `.natvis` files and those you list in its settings. Engine frames can be folded around your code.
- **Attach to process…** (palette or the Debug button's menu): debug an editor or a game started elsewhere. Stop becomes **Detach**: Fennec never kills a process it did not start.
- **Engine symbols**: without them (a launcher install without the "Editor symbols for debugging" option), your code still debugs; engine frames show as `UnrealEditor-Engine.dll+0x1a2b3c` and cannot be stepped into. A notice says how to get them. The Microsoft public symbol server is off by default (setting).

### Local AI (optional, off by default)

- **Semantic code search** (v0.7, module `ai`): search the code by meaning, in English or French ("where is the damage applied"), from the Search view. One click downloads a small embedding model (about 350 MB) that runs on your GPU or CPU in a separate process, loaded on demand and unloaded when idle. The project is read once ("Prepare semantic search", about 10 minutes for a large Unreal project), then kept up to date in the background, paused during builds and Play. Nothing leaves your machine.
- **Explanations** (v0.8, module `ai`, option "Explanations"): right-click in the viewer to explain a symbol or a file, or click ✨ on a problem or a console error. A small local model (Qwen3-4B, 2.5 GB, downloaded on the first request) answers in a side panel, in your UI language, with clickable `file:line` references, from the code and the declarations the index finds around it. Or point it at a model you already run with Ollama or LM Studio on your machine. Nothing leaves your machine.

### For your coding agent (optional, off by default)

- **Read-only MCP server**: an external agent such as Claude Code can ask the running Fennec what it knows: open projects, deduplicated problems, the Unreal editor log, the last build output, go to definition, who includes a file, a file outline and semantic search. Turn on Settings > General > "Allow external agents (MCP)", then register it once with the command shown there, for example:

  ```sh
  claude mcp add fennec -- "C:\Users\<you>\AppData\Local\Fennec\fennec.exe" mcp
  ```

  Fennec only answers: it never calls the agent, and no tool changes anything. The connection is a local pipe open to your Windows user only, and only while the setting is on. See [ADR-0010](docs/adr/0010-mcp-server.md).
- **Hand-off and Copy context**: pick Claude Code, Codex CLI or your own command in Settings > General > "External agent", then click "Ask the external agent" on a problem or a console error, or right-click a selection or a symbol in the viewer. Fennec writes the same context its local explanations use (the code, plus the declarations it uses) to a Markdown file and opens the agent on it in a new terminal at the project root; then it is out of the loop, it never reads the answer. "Copy context" puts that Markdown on the clipboard, with or without an agent. See [ADR-0011](docs/adr/0011-agent-handoff-without-a-shell.md).

### Other

- **Modules** you can switch on and off (Unreal, .NET, AI, Debugger), each with its own settings. Configurable shortcuts (Visual Studio defaults: F5, Ctrl+F5, Shift+F5, Ctrl+Shift+B), command palette (Ctrl+Shift+P), English and French UI, light and dark themes. Settings can be exported to a file and imported by someone else.

## What Fennec is not

- **Not a full debugger IDE.** The debugger covers breakpoints, stepping, the call stack and locals of Unreal C++ code; no watch expressions, conditional breakpoints, memory view or thread list, and no C# debugging yet.
- **Not a code editor.** The viewer is read-only and follows the files as your agent or your editor changes them.
- **Not a coding agent.** It embeds none, and it does not show or depend on one.
- **Not a cloud AI service.** Its model runs on your machine (or on a server you run locally, such as Ollama or LM Studio).

## Install

Fennec is **Windows-only** for now (Windows 10/11, x64). Download `Fennec_x.y.z_x64-setup.exe` from [Releases](https://github.com/SixtyOne61/fennec/releases).

Linux and macOS are not supported and not tested. They may come later, at low priority.

Each release has a `SHA256SUMS.txt`. Fennec updates itself from signed releases.

> **v0.1 binaries are not code-signed.** SmartScreen shows "Windows protected your PC": click **More info → Run anyway**. Code signing is planned (SignPath Foundation).

## Performance

Measured with [`scripts/measure-perf.ps1`](scripts/measure-perf.ps1) on the author's workstation: private working set of the whole process tree (Fennec + WebView2) after idle, and time until the UI is loaded. The release workflow adds figures from a GitHub Windows runner to the release notes. Targets and the full history are in [docs/performance.md](docs/performance.md).

| Build | Date | Project | Startup | Idle RAM | Binary |
| --- | --- | --- | --- | --- | --- |
| 0.1.0 | 2026-12-01 | none open | 226 ms | 76.5 MB | 6.2 MB |
| main, 0.7.0 + 3b | 2026-12-04 | Powerz, indexed, semantic search prepared | 258–276 ms | 105.2 MB | – |
| main, 0.7.0 + 3b | 2026-12-04 | Powerz, indexed, semantic search not prepared | 258–276 ms | 88.8 MB | – |

With the AI module on and no model loaded, the idle figures above are the reference. While an explanation model is loaded, its server adds about 3.5 GB of RAM and 3.9 GB of video memory (Qwen3-4B, all layers on the GPU). Both are given back when the model unloads, after 5 minutes idle by default.

## Build from source

Requirements: [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 20+, and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows).

```sh
cd app
npm ci
npm run tauri dev      # run in development
npm run tauri build    # installers in target/release/bundle
```

Tests: `cargo test --workspace` and `npm test` (in `app/`).

## How it is built

A Rust workspace with one crate per responsibility, and a thin Tauri shell with a Svelte 5 UI. See [docs/architecture.md](docs/architecture.md) and the decision records in [docs/adr](docs/adr).

## Roadmap

- **Phase 2, navigation** (v0.4 to v0.6), done: file tree, fuzzy file search and project text search; the C++ symbol index with tree-sitter and optional engine headers; C# symbols.
- **Phase 3, optional local AI** (v0.7 to v0.8), done: semantic code search in the Search view, and explanations ("explain this symbol", "explain this file", "explain this error") in a side panel. Small local models, loaded on demand and unloaded when idle. Nothing leaves your machine.
- **Phase 4, planned** (not shipped yet): audit follow-ups, with no new big feature area.
  - Faster on large projects and kinder to the GPU the Unreal editor needs: AI models unloaded on build and Play, indexing limited to the code folders of Unreal projects, lower idle cost.
  - Diagnosable: a log file and a panic hook.
  - Open to external agents without embedding one: `fennec <file>:<line>` from the command line, a read-only MCP server so an agent can read what Fennec knows, and a button that starts your configured agent with a context file.
  - Ask a question answered from semantic search by the local model; explain a selection; copy an answer.
- **Debugger** (v0.10, module `debug`, off by default), done: breakpoints, stepping, call stack and locals for Unreal C++, launched by Debug or attached. C# (.NET) debugging may follow.

## Contributing

Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in Fennec shall be dual licensed as above, without any additional terms or conditions.
