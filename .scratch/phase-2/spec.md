# Spec: Fennec Phase 2 (navigation)

Status: ready-for-agent

Phase 2 adds code navigation to Fennec: file tree, fuzzy file search, project-wide text search, then a tree-sitter symbol index. Decisions were settled in a grilling session on 2026-12-01. The MVP had not been tested in daily use yet; the author chose not to block Phase 2 on it. MVP fixes go in separate tickets under `.scratch/mvp/` and do not block this work.

## Deliveries

- **2a (v0.2)**: left sidebar, file tree, fuzzy file search, text search, viewer tabs and history. No symbol index.
- **2b (v0.3)**: C++ symbol index (module `index`), go to definition, who includes this file, header/source toggle, go to symbol, file outline.
- **2c**: C# symbols. Started only once 2b is in daily use.

## Goals

- Navigation that works without any toolchain configuration, "best effort" accuracy (see [ADR-0005](../../docs/adr/0005-tree-sitter-not-clangd.md)).
- Idle RAM with no project open stays < 150 MB. New target: Unreal project open and indexed, idle, < 250 MB (whole process tree).
- Works for every project type, including plain folder mode.

## Non-goals

- No code editing: the viewer stays read-only; "Open in external editor" remains the way out.
- No clangd / LSP, no "find all references" (text search covers it), no replace in text search.
- No file operations in the tree (create, rename, delete).
- No preview tab.

## Modules

- File tree, fuzzy file search and text search are in the **core**, loaded on first use (no cost until opened).
- The symbol index is a toggleable module **`index`** (ADR-0002). Disabled: nothing indexed, nothing allocated, frontend code not loaded. Phase 3 `ai` will depend on it.

## 2a: Navigation without index

### Sidebar

- Left sidebar with two views: **Files** and **Search**. Ctrl+B toggles it. Width and visibility remembered per project. Hidden on the welcome screen, shown once a project is open.

### Exclusions

Apply to the tree, fuzzy file search, text search and the index:

- `.gitignore` / `.ignore` honored (crate `ignore`).
- Default excludes: Unreal `Binaries/`, `Intermediate/`, `DerivedDataCache/`, `Saved/`, `.vs/`; .NET `bin/`, `obj/`.
- Extra exclude globs in Settings.
- In the tree only, excluded folders are shown dimmed and collapsed, and can still be opened (e.g. `Saved/Logs`). They never appear in any search.

### File watching

- Crate `notify` (ReadDirectoryChangesW), one watcher per open project, shared by the tree and the index.
- Events debounced (~200 ms); buffer overflow (OneDrive sync, `git checkout`) triggers a full rescan.
- OneDrive "files on demand" placeholders that are not downloaded locally must not be read (reading would download them).

### Fuzzy file search

- Ctrl+P opens a quick picker (same component as the command palette).
- Matching in Rust with `nucleo` on the relative path; recently opened files ranked first; max 50 results.
- `path:42` suffix jumps to line 42.

### Text search

- Ctrl+Shift+F opens the Search view. Options: regex, match case, whole word, include/exclude globs.
- Search as you type (300 ms debounce), cancelled when the query changes, results streamed and grouped by file.
- Cap 10,000 matches, shown when reached. Binary files and files > 2 MB skipped.
- When the engine headers option is on (2b), an "Include engine" checkbox extends the search to the indexed engine folders. Off by default each time.

### Tree actions

- Click opens the file in the viewer.
- Context menu: copy path (absolute / relative), reveal in Explorer, open in external editor.
- "Reveal active file" command.

### Viewer tabs and history

- Opening a file already open switches to its tab (no duplicates).
- Max 15 tabs; beyond that, the least recently used unpinned tab is closed. Tabs can be pinned.
- Ctrl+W closes the tab; Ctrl+Tab switches to the previous tab in MRU order.
- Open tabs are restored when the project is reopened (per-project state).
- Back/Forward (Alt+← / Alt+→): one history per window, across tabs, storing file and line.

## 2b: C++ symbol index (module `index`)

### Storage

See [ADR-0006](../../docs/adr/0006-sqlite-index-cache.md).

- SQLite (`rusqlite`, `bundled`). One database per project at `%LOCALAPPDATA%\Fennec\index\<hash of project path>.db`; one database per engine build for engine headers.
- It is a cache: safe to delete; command "Rebuild index".

### Parsing

- tree-sitter C++ grammar. Indexes C++ wherever found, not only in Unreal projects.
- Unreal macros are masked before parsing (see [ADR-0007](../../docs/adr/0007-mask-unreal-macros.md)): `*_API`, `UCLASS/USTRUCT/UENUM/UINTERFACE/UFUNCTION/UPROPERTY/UMETA(...)`, `GENERATED_BODY()`, `GENERATED_UCLASS_BODY()`, etc. replaced with spaces (offsets preserved). The macro list is extendable in the `unreal` module settings. Tested on real excerpts from Bastion and SpaceL.

### Indexed symbols

Classes, structs, unions, enums and their values, namespaces, functions and methods (declarations and definitions, so `AFoo::Bar` in the `.cpp` links to its declaration in the `.h`), class members (fields, `UPROPERTY`), typedefs and `using`, `#define`, and `#include` directives. Not indexed: local variables, parameters.

### Include resolution

- Match `#include "A/B.h"` by path suffix against indexed files, without recomputing UBT include paths.
- Ties broken by: same folder > same module > project > engine.
- Ctrl+click on an `#include` opens the file.

### Features and keybindings

1. Go to definition: F12 and Ctrl+click in the viewer.
2. Who includes this file.
3. Header/source toggle: Alt+O.
4. Go to symbol in project: Ctrl+T.
5. File outline: Ctrl+Shift+O.

Go to definition ranking for the identifier under the cursor: qualified context (`Foo::` before it) > same file > files included by the current file > project > engine; definitions before declarations. Jump directly when one candidate clearly wins, otherwise show a candidate list.

All keybindings are configurable, like the MVP ones.

### Indexing schedule

- On project open: background thread, low priority, limited to 2 cores by default (setting). Progress in the status bar. Partial results are usable immediately.
- On later opens: reindex only files whose mtime or size changed, then follow the watcher.
- Paused while a build launched by Fennec is running.

### Engine headers option

- Setting in the `index` module, **off by default**.
- Indexes only `Public/` and `Classes/` folders of `Engine/Source` and `Engine/Plugins` (not `Private/`, not `ThirdParty/`). For reference, `Powerz_UE5.7` has 80,435 headers (474 MB) in total before this filter.
- Built once per engine build, same core limit, then treated as frozen (installed build, not watched). Rebuilt when the engine build changes.
- When on, go to definition and Ctrl+T see engine symbols; Ctrl+P and text search stay project-only (see "Include engine" above).

### Performance targets

Added to `scripts/measure-perf.ps1` and `docs/performance.md`:

- Full index of SpaceL (~555 C++ files) < 5 s.
- Open with an up-to-date index: navigation ready < 300 ms.
- Go to definition < 50 ms.
- Idle RAM, Unreal project open and indexed < 250 MB.
- Engine headers index: measured and reported, no threshold.

## 2c: C# symbols

Same `index` module, tree-sitter C# grammar. Classes, structs, interfaces, enums, methods, properties, fields, namespaces. Go to definition and file outline, Ctrl+T. No "who includes" (C# has no includes). Covers .NET projects and Unreal `*.Build.cs` / `*.Target.cs`.

## Test projects (author's machine)

`Bastion` (~456 C++ files), `Sandbox` (~191), `SpaceL` (~555) in `C:\Users\olivi\OneDrive\Desktop\Projects`, engine `Powerz_UE5.7`. The projects live under OneDrive, which is the case to test the watcher and placeholder handling against.
