# Index walk limited to code folders for Unreal projects

Status: ready-for-agent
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
