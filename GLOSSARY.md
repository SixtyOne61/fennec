# Glossary

- **Module**: a feature that can be toggled in Settings, with a manifest and a settings schema (ADR-0002). A disabled module allocates nothing. Examples: `unreal`, `dotnet`, `external-editor`, `index`.
- **Core**: what is always on: project opening, process runner, console, Problems, settings, and (Phase 2) the sidebar, file tree, fuzzy file search and text search.
- **Problem**: a deduplicated diagnostic row in the Problems panel (source, severity, category, normalized message, count).
- **Plain folder mode**: a project opened from a folder with no `.uproject`, `.sln` or project file; no build actions.
- **Viewer**: the read-only CodeMirror file view. Fennec never edits code.
- **Pinned tab**: a viewer tab that is never closed automatically when the 15-tab limit is reached.
- **Index**: the symbol cache built by the `index` module, stored in SQLite under `%LOCALAPPDATA%\Fennec\index` (ADR-0006). Always safe to delete.
- **Symbol**: a named C++ (later C#) entity recorded in the index: class, struct, enum, function, method, member, typedef, macro, namespace. Has declarations and definitions.
- **Engine headers**: the `Public/` and `Classes/` headers of the engine, indexed optionally into one database per engine build, shared by projects.
- **Macro masking**: replacing Unreal macros with spaces before tree-sitter parsing (ADR-0007).
- **Exclusions**: paths left out of the tree searches and the index: `.gitignore`, `.ignore`, `.p4ignore`, default build output folders, user globs (`files.exclude`). The tree shows them dimmed.
- **Fuzzy exclude globs**: setting `files.fuzzy_exclude` (default `*.uasset`, `*.umap`), applied to fuzzy file search only, on top of the exclusions.
- **Fuzzy file list**: the searchable files of a project kept in memory for Ctrl+P, built on first use and updated by the watcher.
- **Recent files**: files recently opened in the viewer (up to 50 per project, in the project state); Go to file (Ctrl+P) ranks them first and lists them for an empty query.
- **Cloud-only file**: a OneDrive placeholder whose content is not on disk; Fennec never opens it (reading would download it).
