# Engine headers index

Status: done
Type: task
Blocked by: 10, 12

Spec: "Engine headers option". [ADR-0006](../../../docs/adr/0006-sqlite-index-cache.md).

## Acceptance

- Setting `engine_headers` of the `index` module, off by default, used only for Unreal projects with a resolved engine.
- Indexes the `Public/` and `Classes/` folders under `Engine/Source` and `Engine/Plugins` (not `Private/`, not `ThirdParty/`) into one database per engine build, shared by projects, same core limit, then frozen (not watched). Rebuilt when the engine build changes.
- Go to definition and Ctrl+T see engine symbols after project ones; Ctrl+P stays project-only. The "Include engine" checkbox of text search extends it to those folders, off at each start.
- Progress in the status bar; turning the option off stops it.
- Tests: folder selection, build change detection. Measured on `Powerz_UE5.7`: time, database size, RAM; reported in `docs/performance.md`.

## Done

- `engine_headers` setting (off by default), `fennec-index::engine`: `is_engine_header`, `scan`, `engine_database` (`engine-<folder hash>-<build hash>.db`, other builds of the same folder deleted), `Index::open_engine` (frozen through a `complete` marker, no watcher), `Index::set_engine` (symbols, definitions, includes, Ctrl+T consult it after the project; its own includes are not followed).
- Text search: `ExtraTree` in `fennec-files`, "Include engine" checkbox (shown while the engine is attached, off at each start). Engine files are reported with their absolute path.
- Status bar shows the engine progress; turning the option off drops the index, which stops it.
- Measured on `Powerz_UE5.7`: see `docs/performance.md`.
- Known limits: two windows opening the same engine for the first time share one index (the second shows progress only through its own project events); the outline works on engine headers opened from go to definition, "who includes" and the header/source toggle stay project-only.
