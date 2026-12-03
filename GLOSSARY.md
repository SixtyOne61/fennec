# Glossary

- **Module**: a feature that can be toggled in Settings, with a manifest and a settings schema (ADR-0002). A disabled module allocates nothing. Examples: `unreal`, `dotnet`, `external-editor`, `index`.
- **Core**: what is always on: project opening, process runner, console, Problems, settings, and (Phase 2) the sidebar, file tree, fuzzy file search and text search.
- **Problem**: a deduplicated diagnostic row in the Problems panel (source, severity, category, normalized message, count).
- **Plain folder mode**: a project opened from a folder with no `.uproject`, `.sln` or project file; no build actions.
- **Viewer**: the read-only CodeMirror file view. Fennec never edits code.
- **Pinned tab**: a viewer tab that is never closed automatically when the 15-tab limit is reached.
- **Index**: the symbol cache built by the `index` module, stored in SQLite under `%LOCALAPPDATA%\Fennec\index` (ADR-0006). Always safe to delete.
- **Symbol**: a named C++ or C# entity recorded in the index: class, struct, interface, enum, function, method, field, property, typedef, macro, namespace. Has declarations and definitions. C++ scopes are written `A::B`, C# ones `A.B`.
- **Engine headers**: the `Public/` and `Classes/` headers of `Engine/Source` and `Engine/Plugins`, indexed optionally (setting `engine_headers`, Unreal projects) into one database per engine build, shared by projects. Frozen: built once, never watched, rebuilt only when the engine build changes. Go to definition and Ctrl+T list them after the project's own symbols; text search covers them with "Include engine".
- **Counterpart**: the header of a source file or the source of a header (Alt+O), found by name, in the same folder or in the mirrored `Public`/`Private` (`Classes`, `Internal`) folder of the module.
- **Candidate**: a place where the name under the cursor may be defined. Go to definition jumps to the first one when it clearly wins (a class over its own constructors, the written scope, the same file...) and lists them otherwise.
- **Local declaration**: the declaration of a local variable or parameter, found by go to definition by parsing the open file (the index never records locals). The closest one in scope wins; names reached through `.`, `->` or `::` are never locals.
- **Macro masking**: replacing Unreal macros with spaces before tree-sitter parsing (ADR-0007).
- **Exclusions**: paths left out of the tree searches and the index: `.gitignore`, `.ignore`, `.p4ignore`, default build output folders, user globs (`files.exclude`). The tree shows them dimmed.
- **Fuzzy exclude globs**: setting `files.fuzzy_exclude` (default `*.uasset`, `*.umap`), applied to fuzzy file search only, on top of the exclusions.
- **Fuzzy file list**: the searchable files of a project kept in memory for Ctrl+P, built on first use and updated by the watcher.
- **Recent files**: files recently opened in the viewer (up to 50 per project, in the project state); Go to file (Ctrl+P) ranks them first and lists them for an empty query.
- **Cloud-only file**: a OneDrive placeholder whose content is not on disk; Fennec never opens it (reading would download it).
