# Changelog

## [0.2.0](https://github.com/SixtyOne61/fennec/compare/v0.1.0...v0.2.0) (2026-12-02)


### Features

* **app:** accent color as a setting (blue, teal, indigo) ([07c5300](https://github.com/SixtyOne61/fennec/commit/07c5300ef4d40df45575893291f37689f3bc8dd2))
* **app:** add Klein blue to the accent colors ([e23c143](https://github.com/SixtyOne61/fennec/commit/e23c14382afee7dad2a58cd393c7589af948f428))
* **app:** check for updates and install them from the app ([feb1ac9](https://github.com/SixtyOne61/fennec/commit/feb1ac9ac7d61fe0e166415aba4e921899b8b2a0))
* **app:** guide the user from the empty states ([798361d](https://github.com/SixtyOne61/fennec/commit/798361d339c97174da3d97ed448e2cafb9eb81a5))
* **app:** keyboard navigation, text filter and grouping in Problems ([0ae6095](https://github.com/SixtyOne61/fennec/commit/0ae6095e411fe41d13ec39867498a638170219c4))
* **app:** neutral palette with one source per theme and AA contrast ([0ed1a4f](https://github.com/SixtyOne61/fennec/commit/0ed1a4f82c0f8a9bbab4957615d42226c7fd336c))
* **app:** never drop crash toasts and keep a toast history ([45e29ad](https://github.com/SixtyOne61/fennec/commit/45e29ad0eaa18986eb4315530f1f96bcacf577be))
* **app:** remember the workspace layout per project ([0ef4c39](https://github.com/SixtyOne61/fennec/commit/0ef4c39d4db27e3468bc4b788ff8b3dde56d54e2))
* **app:** simpler toolbar with one selection button and Stop in Play's place ([68001ee](https://github.com/SixtyOne61/fennec/commit/68001ee819f8b3f2b6c018c80cb5cf72609c24dc))
* **app:** stop stealing the bottom tab and keep console state per tab ([a0b15cb](https://github.com/SixtyOne61/fennec/commit/a0b15cb72a24710dd346129e9be45c96a7a7c2a0))


### Bug Fixes

* **app:** back off editor discovery after a failure and show it ([2ca88fa](https://github.com/SixtyOne61/fennec/commit/2ca88fa33d7ec412bdae24ea5121c32149205f0c))
* **diagnostics:** report handled ensures as errors, not crashes ([377e80f](https://github.com/SixtyOne61/fennec/commit/377e80ff283b5bf2ecd929815bb0d54b1e59616d))
* **unreal:** detect the editor from the process list before probing its log ([3c261d5](https://github.com/SixtyOne61/fennec/commit/3c261d5515cfc7db167dde8b46ba7feb95026267))
* **unreal:** stop the new-session loop after the editor log is replaced ([d8f301a](https://github.com/SixtyOne61/fennec/commit/d8f301a8c7a95fdb65cfa7af23659f17092747dd))


### Performance Improvements

* **console:** stop copying the index array and rescanning categories per batch ([09d13a7](https://github.com/SixtyOne61/fennec/commit/09d13a74b9a0711d70b7bd6bedd36f2a0694604d))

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
