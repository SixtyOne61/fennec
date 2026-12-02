# ADR-0006: Symbol index stored in SQLite as a local cache

Status: accepted (2026-12-01)

## Context

An indexed Unreal project must stay under 250 MB of idle RAM, and the optional engine headers index covers tens of thousands of files shared by every project on the same engine build.

## Decision

The index lives on disk in SQLite (`rusqlite`, `bundled` feature), not in memory:

- one database per project: `%LOCALAPPDATA%\Fennec\index\<hash of project path>.db`;
- one database per engine build for engine headers, shared between projects.

It goes in `%LOCALAPPDATA%`, not `%APPDATA%`, because it is a cache and must not roam with the profile. Deleting it is always safe; "Rebuild index" recreates it.

## Consequences

- Memory stays flat whatever the project size; queries rely on SQLite indexes.
- About 1 MB more in the binary.
- Incremental updates on later opens compare mtime and size per file.
- Nothing is written inside the project, consistent with the MVP rule.
