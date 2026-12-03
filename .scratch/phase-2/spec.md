# Spec: Fennec Phase 2 (navigation)

Status: ready-for-agent

Phase 2 adds code navigation to Fennec: file tree, fuzzy file search, project-wide text search, then a tree-sitter symbol index. Decisions were settled in a grilling session on 2026-12-01 and completed on 2026-12-02 before implementation (versions, layout, memory use, crates, `.p4ignore`). The MVP had not been tested in daily use yet; the author chose not to block Phase 2 on it. MVP fixes go in separate tickets under `.scratch/mvp/` and do not block this work.

## Deliveries

- **2a (v0.4)**: left sidebar, file tree, fuzzy file search, text search, viewer tabs and history. No symbol index.
- **2b (v0.5)**: C++ symbol index (module `index`), go to definition, who includes this file, header/source toggle, go to symbol, file outline, optional engine headers. **Delivered** (tickets 07 to 14 in `.scratch/phase-2/issues/`), waiting for the author's validation in daily use before the release.
- **2c (v0.6)**: C# symbols. **Delivered** (ticket 15 in `.scratch/phase-2/issues/`), waiting for the author's validation in daily use before the release.

## Goals

- Navigation that works without any toolchain configuration, "best effort" accuracy (see [ADR-0005](../../docs/adr/0005-tree-sitter-not-clangd.md)).
- Idle RAM with no project open stays < 150 MB. New target: Unreal project open and indexed, idle, < 250 MB (whole process tree).
- Works for every project type, including plain folder mode.

## Non-goals

- No code editing: the viewer stays read-only; "Open in external editor" remains the way out.
- No clangd / LSP, no "find all references" (text search covers it), no replace in text search.
- No file operations in the tree (create, rename, delete).
- No preview tab.

## Code layout

- Core file features (exclusions, tree listing, watcher, fuzzy file list, text search) live in a new crate **`fennec-files`**, not in `fennec-core`.
- The 2b index lives in its own crate **`fennec-index`**, which uses the `fennec-files` watcher.

## Modules

- File tree, fuzzy file search and text search are in the **core**, loaded on first use (no cost until opened).
- The symbol index is a toggleable module **`index`** (ADR-0002). Disabled: nothing indexed, nothing allocated, frontend code not loaded. Phase 3 `ai` will depend on it.

## 2a: Navigation without index

### Sidebar

- Left sidebar with two views: **Files** and **Search**. Ctrl+B toggles it. Hidden on the welcome screen, shown once a project is open.
- Full height between the toolbar and the status bar. The right column holds the viewer above the bottom panel.
- Remembered per project, in the existing workspace layout: sidebar width and visibility, active view, expanded tree folders. Folders that no longer exist are dropped silently.

### Exclusions

Apply to the tree, fuzzy file search, text search and the index:

- `.gitignore`, `.ignore` and `.p4ignore` honored (crate `ignore`). Only `.p4ignore` files found in the project or its parents; the `P4IGNORE` variable and P4 config are not read.
- Default excludes: Unreal `Binaries/`, `Intermediate/`, `DerivedDataCache/`, `Saved/`, `.vs/`; .NET `bin/`, `obj/`.
- Extra exclude globs in Settings.
- In the tree only, excluded folders are shown dimmed and collapsed, and can still be opened (e.g. `Saved/Logs`). They never appear in any search.

### Unreal assets

- `Content/` is shown normally in the tree.
- Ctrl+P skips `*.uasset` and `*.umap` by default, through a setting of its own ("fuzzy search exclude globs"), separate from the global exclusions.
- Text search skips them as binary files.
- Clicking a binary file in the tree does not open the viewer: it shows "Binary file" with "Reveal in Explorer". Opening an asset in the Unreal editor from the tree is out of scope.

### Memory use

Unreal projects reach ~300,000 files (Powerz: 291,857 files, 12,513 searchable after exclusions and assets). Nothing is kept per file unless needed:

- **Tree**: no full walk. A folder is listed when expanded; only expanded folders are kept and updated by the watcher. Large folders are virtualized.
- **Fuzzy file list**: full walk on first use of Ctrl+P or the Search view, keeping only searchable files, stored compactly (each folder name once, files point to their parent). Kept up to date by the watcher. `nucleo` items are built when the picker opens and freed when it closes.
- **Text search**: keeps nothing; each search walks the disk in parallel (crate `ignore`).
- **Watcher**: started on first use of the tree, Ctrl+P or search (in 2b, on project open when `index` is on). One recursive handle, fixed buffer; events in excluded folders are dropped at once (`Intermediate/` churns during builds).
- **Target**: on a generated 300,000-file project (250,000 `.uasset`, 30,000 code files), RAM after Ctrl+P is < 20 MB above the idle baseline. Measured by `scripts/measure-perf.ps1`.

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
- "Reveal active file" command. The tree does not follow the active tab otherwise.

### Viewer tabs and history

- Tab bar above the viewer. When the last tab closes, the viewer disappears and the bottom panel takes the whole column, as in the MVP.
- Opening a file already open switches to its tab (no duplicates).
- Max 15 tabs; beyond that, the least recently used unpinned tab is closed. Tabs can be pinned.
- Ctrl+W closes the tab; Ctrl+Tab switches to the previous tab in MRU order.
- Open tabs are restored when the project is reopened (per-project state). Tabs whose file no longer exists are dropped silently.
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

Classes, structs, unions, enums and their values, namespaces, functions and methods (declarations and definitions, so `AFoo::Bar` in the `.cpp` links to its declaration in the `.h`), class members (fields, `UPROPERTY`), typedefs and `using`, `#define`, and `#include` directives. Not indexed: local variables, parameters. Go to definition still reaches them: it first parses the open file and jumps to the closest declaration in scope (the *local declaration* lookup), then falls back to the index.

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

## 2a delivery

Tickets in `.scratch/phase-2/issues/` (01 to 06), one commit each on `main`, validated by the author in daily use on Bastion, Sandbox, SpaceL and Powerz. v0.4 is released once all six are validated. 2b tickets are written after 2a ships.

## 2b delivery

Tickets 07 to 14 in `.scratch/phase-2/issues/`. Measured on the author's workstation (see `docs/performance.md`): SpaceL (277 C++ files) indexes in 0.8 s, reopens in 35 ms, go to definition takes under 8 ms; the engine headers of `Powerz_UE5.7` (24,748 headers, 789,658 symbols, 140 MB) take 32 to 125 s once. Left for the author: the idle RAM of the whole app with a project open and indexed (Fennec cannot be measured while another instance runs), and v0.5.0 with the `release` skill.

## 2c: C# symbols

**Reference before 2c:** whole app RAM (WebView2 included) with an Unreal project open and indexed, after a long session with console logs: 172 MB on v0.5.1, target < 250 MB (see `docs/performance.md`). 2c must stay under the same target.

Same `index` module, tree-sitter C# grammar. Classes, structs, interfaces, enums, methods, properties, fields, namespaces. Go to definition and file outline, Ctrl+T. No "who includes" (C# has no includes). Covers .NET projects and Unreal `*.Build.cs` / `*.Target.cs`.

Delivered in ticket 15. Scopes are written with `.`; there is no `using` awareness (see the ticket's limits). Measured: see "C# symbols (phase 2c)" in `docs/performance.md`.

## Test projects (author's machine)

`Bastion` (~456 C++ files), `Sandbox` (~191), `SpaceL` (~555) in `C:\Users\olivi\OneDrive\Desktop\Projects`, engine `Powerz_UE5.7`. The projects live under OneDrive, which is the case to test the watcher and placeholder handling against.

Large project: `Powerz` at `C:\Users\olivi\Desktop\Powerz\P4V\Branch\Powerz` (Perforce, 291,857 files, 12,513 searchable, 9,006 `.h`/`.cpp`/`.cs`), for manual validation of Ctrl+P, the tree and the watcher.
