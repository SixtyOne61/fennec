<p align="center">
  <img src="app/src-tauri/icons/128x128@2x.png" width="96" alt="Fennec logo" />
</p>

<h1 align="center">Fennec</h1>

<p align="center">
  A tiny launcher for <b>Unreal Engine</b> and <b>.NET</b> projects: build, run, stop, and see every error, without a multi-gigabyte IDE.
</p>

---

Fennec does the part of an IDE you use all day when you code elsewhere: pick a configuration, build, launch, watch the logs, jump to the error. It stays light: **~75 MB of RAM at idle for the whole app (WebView included) and ~0.2 s to start**.

## Features (v0.1)

- **Open anything**: a `.uproject`, `.sln`, `.slnx`, `.csproj`, or just a folder (Fennec finds the project). Recent projects, drag and drop, `fennec <path>`, and **"Open with Fennec"** in the Windows Explorer folder menu.
- **Build / Rebuild / Clean / Play / Stop** with configuration, platform and target selectors.
  - Unreal: UnrealBuildTool through `Build.bat`, editor or `-game`, engine found from the `.uproject` (launcher installs, source and custom installed builds).
  - .NET: `dotnet build / run / clean`, startup project picked among executables.
  - **Play** builds first, then launches. **Stop** kills the whole process tree (and never touches sessions you started elsewhere).
- **Unreal editor log, live**: follows `Saved/Logs/<Project>.log`, even for editor sessions started outside Fennec. Filter by level, mute noisy categories (remembered per project), search, auto-scroll that pauses when you scroll up.
- **Errors you cannot miss**: badges, colored lines, a toast on the first error of a session, and a system notification when Fennec is in the background. Crashes, asserts and ensures are their own level, with the call stack folded into one item. Errors repeated every frame are grouped with a counter.
- **Problems panel** for build, editor and run problems (MSVC, clang, MSBuild/dotnet, Unreal Header Tool, Unreal logs). Click to open the file at the line in a built-in viewer, or in your editor (VS Code, Rider, Visual Studio, Notepad++, Sublime, custom).
- **Talks to the running Unreal editor** (Python remote execution, enabled automatically on editors Fennec launches): open an asset from a log line, trigger a **Live Coding** compile (also used instead of a build when the editor is open), bring the editor to front. Plus regenerate project files and a deep clean that shows folder sizes first.
- **Semantic code search, local and optional** (v0.7, module `ai`, off by default): search the code by meaning, in English or French ("where is the damage applied"), from the Search view. One click downloads a small embedding model (about 350 MB) that runs on your GPU or CPU in a separate process, loaded on demand and unloaded when idle. The project is read once ("Prepare semantic search", about 10 minutes for a large Unreal project), then kept up to date in the background, paused during builds and Play. Nothing leaves your machine.
- **Explanations, local and optional** (v0.8, module `ai`, option "Explanations"): right-click in the viewer to explain a symbol or a file, or click ✨ on a problem or a console error. A small local model (Qwen3-4B, 2.5 GB, downloaded on the first request) answers in a side panel, in your UI language, with clickable `file:line` references, from the code and the declarations the index finds around it. Or point it at a model you already run with Ollama or LM Studio on your machine. Nothing leaves your machine.
- **Modules** you can switch off (Unreal, .NET), each with its own settings. Configurable shortcuts (Visual Studio defaults: F5, Ctrl+F5, Shift+F5, Ctrl+Shift+B), command palette (Ctrl+Shift+P), English and French UI, light and dark themes.

Not in v0.1: no debugger, no code editing (read-only viewer), no file index or AI. See the [roadmap](#roadmap).

## Install

Fennec is **Windows-only** for now (Windows 10/11, x64). Download `Fennec_x.y.z_x64-setup.exe` from [Releases](https://github.com/SixtyOne61/fennec/releases).

Linux and macOS are not supported and not tested. They may come later, at low priority.

Each release has a `SHA256SUMS.txt`. Fennec updates itself from signed releases.

> **v0.1 binaries are not code-signed.** SmartScreen shows "Windows protected your PC": click **More info → Run anyway**. Code signing is planned (SignPath Foundation).

## Performance

Measured on each release with [`scripts/measure-perf.ps1`](scripts/measure-perf.ps1): private working set of the whole process tree (Fennec + WebView2) after 10 s idle, and time until the UI is loaded. History in [docs/performance.md](docs/performance.md).

| Version | Startup | Idle RAM | Binary |
| --- | --- | --- | --- |
| 0.1.0 | 226 ms | 76.5 MB | 6.2 MB |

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

- **Phase 2, navigation**, in three steps:
  - **2a**: sidebar with file tree, fuzzy file search, project-wide text search, viewer tabs and back/forward history.
  - **2b**: C++ symbol index with tree-sitter (go to definition with F12 or Ctrl+click, who includes this file, header/source toggle with Alt+O, go to symbol with Ctrl+T, file outline with Ctrl+Shift+O), incremental background indexing, optional engine headers. Done, in daily validation before v0.5.
  - **2c**: C# symbols (go to definition, go to symbol and file outline also work in `.cs` files, `*.Build.cs` and `*.Target.cs` included). Done, in daily validation before v0.6.
- **Phase 3, optional local AI**, with small local models loaded on demand and unloaded when idle. Nothing leaves your machine.
  - **3a**: semantic code search in the Search view. Done (v0.7).
  - **3b**: explanations ("explain this symbol", "explain this file", "explain this error") with a small local LLM in a side panel. Done, in daily validation before v0.8.

## Contributing

Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in Fennec shall be dual licensed as above, without any additional terms or conditions.
