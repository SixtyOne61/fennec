# Changelog

From 0.2.0 on, the notes of each version are in [docs/releases](docs/releases) and on the [GitHub releases](https://github.com/SixtyOne61/fennec/releases).

## 0.1.0 (2026-12-01)

First release: the launcher MVP (Phase 1).

### Features

* Open a `.uproject`, `.sln`, `.slnx`, `.csproj` or a folder; recent projects, drag and drop, command line, Explorer context menu
* Build, Rebuild, Clean, Play (build then launch), Run without build, Stop (whole process tree)
* Unreal: engine discovery (custom installed builds, launcher, source), targets from `*.Target.cs`, editor or `-game`
* Unreal editor log followed live, including sessions started outside Fennec; level/category/text filters
* Problems panel with deduplication; crash/assert/ensure level with folded call stacks; toasts and system notifications
* Talk to the running editor through Python remote execution: open assets, Live Coding (also instead of a blocked build), focus editor
* Regenerate project files and deep clean with folder sizes
* .NET: dotnet build/run/clean, startup project selection, unhandled exceptions reported as crashes
* Read-only code viewer (CodeMirror) and "open in external editor"
* Toggleable modules with generated settings, configurable shortcuts, command palette, English and French UI, light and dark themes
* CI on Windows, Linux and macOS; installers and signed updater manifest built on release
