# Index walk limited to code folders for Unreal projects

Status: done
Type: task

Audit §3.1. `Indexer::scan` (`crates/fennec-index/src/indexer.rs`) walks the whole project to find C++ and C# files, `Content/` included (not excluded by default). On Powerz (291,857 files, 250k `.uasset`) reopening with an up-to-date index takes about 38 s (`docs/performance.md`, "Powerz reopens slowly") for 9,031 code files. Unreal code never lives in `Content/`.

## Acceptance

- For an Unreal project the project index walks only its code roots: `Source/`, and `Plugins/` where the walk does not enter `Content/`, `Resources/`, `Binaries/`, `Intermediate/`, `Saved/`, `DerivedDataCache/` folders (at any depth under `Plugins/`). The roots are given to the index by the `Session` (an option of `Index::open`, e.g. `code_roots: Option<Vec<PathBuf>>`); other projects (.NET, plain folders) keep the whole-project walk.
- Watcher changes for code files outside the code roots are ignored by the index, so the walk and the incremental updates agree.
- The user exclusions (`files.exclude`, `.p4ignore`, `.gitignore`) still apply inside the roots.
- An index built before this change stays valid (no forced rebuild); files now outside the roots are removed from it on the next sync.
- Tests: an Unreal-shaped temp project (`Source/`, `Plugins/X/Source/`, `Plugins/X/Content/fake.h`, `Content/fake.cpp`) indexes only the code roots; watcher events outside the roots are ignored; non-Unreal projects unchanged.
- `index_project` example gains the same roots for Unreal projects, so `measure-perf.ps1 -Index` measures the new walk.
- `docs/architecture.md` (Symbol index) updated. The Powerz measure itself is ticket 14.

## Answer

Done on 2026-12-04.

- `IndexOptions::code_roots: Option<Vec<PathBuf>>` (default `None`: whole-project walk, as before). `Index::open` reads it once and keeps the roots relative to the project (roots outside it are dropped); `set_options` leaves them alone, so the settings path (`options_from`, always `None`) cannot reset them. Engine indexes ignore the field.
- `fennec_index::UNREAL_CODE_ROOTS` (`Source`, `Plugins`) and `unreal_code_roots(root)`. Under the roots the walk never enters `Content`, `Resources`, `Binaries`, `Intermediate`, `Saved` or `DerivedDataCache` (any depth, any case). Decision: the skip list applies under `Source/` too, not only `Plugins/`: Unreal modules hold no code there, and one rule keeps the walk and the watcher filter simple.
- `fennec_files::Exclusions::walk_builder_in(dirs, skip_dir)`: the same walker as `walk_builder` (ignore files read from parents too, default folders, `files.exclude`) over several folders, plus a folder-name filter. The walker always enters its starting folders, so `scan` leaves out a root that is missing or excluded itself (e.g. `Plugins/` in `files.exclude`).
- Watcher: `apply_changes` skips C++/C# files outside the roots (`in_code_roots`, case-insensitive on the `/` relative path), so the walk and the incremental updates agree.
- Old databases stay valid: relative paths are unchanged, the next sync removes the files now outside the roots and parses nothing else (tested).
- `Session::sync_index` passes `unreal_code_roots(files.root())` when the project is an `UnrealProject`; .NET projects and plain folders keep `None`.
- `index_project` example: a folder holding a `.uproject` gets the same roots, so `measure-perf.ps1 -Index` measures the new walk.
- Tests: Unreal-shaped temp project (`Source/`, `Plugins/X/Source/`, `Plugins/X/Content/fake.h`, `Plugins/X/Resources/`, nested `Plugins/Group/Y/Content/`, `Content/fake.cpp`, `Tools/*.cs`, a `.gitignore` inside `Source/`) indexes only the code roots; the same project without roots keeps the whole walk; watcher events outside the roots are ignored; an index built with the whole walk drops the outside files without reparsing; root matching ignores case; `walk_builder_in` keeps the exclusions and skips the named folders.
- `docs/architecture.md` (Symbol index) updated.
- **Left to ticket 14**: the Powerz reopen measure (and the "Powerz reopens slowly" note of `docs/performance.md`). Not timed here: no large Unreal project was used in this worktree.
