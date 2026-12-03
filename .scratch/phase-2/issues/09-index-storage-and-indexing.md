# Index storage, indexing schedule and the `index` module

Status: done
Type: task
Blocked by: 08

Spec: "Storage", "Indexing schedule", "Modules". [ADR-0006](../../../docs/adr/0006-sqlite-index-cache.md), [ADR-0002](../../../docs/adr/0002-feature-modules.md).

## Acceptance

- SQLite (`rusqlite`, `bundled`), one database per project at `%LOCALAPPDATA%\Fennec\index\<hash of project path>.db`; tables `files(path, mtime, size)`, `symbols`, `includes`, indexed on name and on file. A schema version: an older or unreadable database is deleted and rebuilt.
- First open walks the project (same exclusions as the tree and search, C++ extensions only) on a low-priority background thread limited to `threads` cores (default 2, setting).
- Later opens reindex only files whose mtime or size changed and drop deleted ones, then follow the watcher (`ProjectFiles::subscribe`); a `Rescan` re-checks mtimes.
- Partial results are queryable while indexing. Progress (done / total) is shown in the status bar.
- Indexing is paused while a build launched by Fennec is running.
- OneDrive placeholders are never read.
- Module `index` (default enabled, no dependency) with settings `threads`, `engine_headers` (off), `extra_macros`. Disabled: nothing opened, nothing allocated, frontend code not loaded.
- Command "Rebuild index" in the palette: deletes the database and starts again.
- Tests: indexing a temp project, incremental update after edit / delete / create, rebuild after a schema change, query while indexing.
