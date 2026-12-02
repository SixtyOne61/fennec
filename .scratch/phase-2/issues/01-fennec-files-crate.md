# Crate `fennec-files`: exclusions, folder listing, watcher, fuzzy file list

Status: ready-for-agent
Type: task

Spec: `.scratch/phase-2/spec.md`, sections "Code layout", "Exclusions", "Unreal assets", "Memory use", "File watching". Decided 2026-12-01/02.

Backend foundation for tickets 02 to 04. No UI in this ticket.

## Acceptance

- New workspace crate `crates/fennec-files`, added to `docs/architecture.md`.
- **Exclusions**: one type answering "is this path excluded" for the tree, the fuzzy list and text search. Honors `.gitignore`, `.ignore`, `.p4ignore` (crate `ignore`, `.p4ignore` as a custom ignore filename; `P4IGNORE` not read), the default excludes (Unreal `Binaries/`, `Intermediate/`, `DerivedDataCache/`, `Saved/`, `.vs/`; .NET `bin/`, `obj/`) and user globs from a new setting in `fennec-settings`.
- **Fuzzy exclude globs**: separate setting, default `*.uasset`, `*.umap`; applies to the fuzzy list only.
- **Folder listing**: list one folder on demand (name, is dir, excluded flag) without reading file contents. Excluded entries are returned flagged, not hidden.
- **Fuzzy file list**: full walk (parallel, `ignore` crate), keeps only searchable files, compact storage (folder names interned once, files point to their parent; no `String` per full path). Incremental add/remove from watcher events.
- **Watcher** (`notify`, one recursive handle per project): debounced ~200 ms; events in excluded folders dropped immediately; buffer overflow triggers a full rescan event; started lazily (first call), stopped when the project closes.
- **OneDrive placeholders**: files with the "recall on data access" / offline attributes are never opened (listing only uses metadata).
- Tests first for the pure parts: exclusion rules (defaults, gitignore, p4ignore, user globs, fuzzy globs), compact list add/remove/iteration, debounce/coalescing logic.
- `scripts/measure-perf.ps1`: generates a 300,000-file project (250,000 `.uasset`, 30,000 code files) in a temp folder and measures RAM after building the fuzzy list. Target < 20 MB above idle; result added to `docs/performance.md`.
