# Text search without a disk walk; semantic reopen by date and size

Status: ready-for-agent
Type: task

Audit §3.1. Text search walks the disk on every query: on Powerz 2.2 s of a 2.7 s search is the walk itself. The semantic pipeline's pass with nothing to embed (project open, watcher rescan) reads and hashes every file again: 22 s in the background on Powerz.

## Acceptance

- **Text search** (`crates/fennec-files/src/search.rs`) iterates an in-memory list of the project's searchable files instead of walking the disk. The list is built on first use (by the same walk as today), kept up to date by the project watcher (created, removed; a rescan rebuilds it), and dropped with the project. Files with a binary extension are not in it. Files left out of the fuzzy list only by `fuzzy_exclude` must still be searched: share the walk with the fuzzy list (`ProjectFiles::with_fuzzy_list`) where possible, with a flag per entry, rather than holding two lists. Search results, include/exclude globs and cancellation behave as today.
- Memory: on the generated 300k project of `scripts/measure-perf.ps1 -FuzzyList`, the list costs at most a few MB more than the fuzzy list alone (report the number in the ticket answer from the `fuzzy_memory` example).
- **Semantic reopen** (`crates/fennec-ai/src/pipeline.rs`, `vectors.rs`): the store keeps, per file, its modification time and size; a pass skips files whose date and size did not change without reading them, and only reads and hashes the others (hash comparison stays the source of truth for those). Store schema migrated in place (no forced re-embedding of a prepared project).
- Tests: search over the in-memory list (watcher created/removed/rescan, fuzzy-excluded files still searched, binary files skipped), pipeline skips unchanged files without reading them (count reads), store migration.
- `docs/architecture.md` (Project files, Semantic search) updated. The Powerz measures are ticket 14.
