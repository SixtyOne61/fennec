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
- **Modules** you can switch off (Unreal, .NET), each with its own settings. Configurable shortcuts (Visual Studio defaults: F5, Ctrl+F5, Shift+F5, Ctrl+Shift+B), command palette (Ctrl+Shift+P), English and French UI, light and dark themes.

Not in v0.1: no debugger, no code editing (read-only viewer), no file index or AI. See the [roadmap](#roadmap).

## Install

Download the installer for your OS from [Releases](https://github.com/SixtyOne61/fennec/releases):

| OS | File |
| --- | --- |
| Windows 10/11 | `Fennec_x.y.z_x64-setup.exe` |
| Linux | `.AppImage` or `.deb` |
| macOS (Apple Silicon and Intel) | `.dmg` |

Each release has a `SHA256SUMS.txt`. Fennec updates itself from signed releases.

> **v0.1 binaries are not code-signed.** On Windows, SmartScreen shows "Windows protected your PC": click **More info → Run anyway**. On macOS, right-click the app → **Open** the first time. Code signing is planned (SignPath Foundation for Windows).

## Performance

Measured on each release with [`scripts/measure-perf.ps1`](scripts/measure-perf.ps1): private working set of the whole process tree (Fennec + WebView2) after 10 s idle, and time until the UI is loaded. History in [docs/performance.md](docs/performance.md).

| Version | Startup | Idle RAM | Binary |
| --- | --- | --- | --- |
| 0.1.0 | 226 ms | 76.5 MB | 6.2 MB |

## Build from source

Requirements: [Rust](https://rustup.rs) (stable), [Node.js](https://nodejs.org) 20+, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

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

- **Phase 2, navigation**: file tree, fuzzy file search, project-wide text search, symbol index with tree-sitter (go to definition, who includes this file), incremental background indexing.
- **Phase 3, optional local AI**: semantic code search and "explain this file" with a small local model, loaded on demand and unloaded when idle. Nothing leaves your machine.

## Contributing

Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. Unless you explicitly state otherwise, any contribution you submit for inclusion in Fennec shall be dual licensed as above, without any additional terms or conditions.
