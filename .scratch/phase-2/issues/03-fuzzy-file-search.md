# Ctrl+P fuzzy file search

Status: ready-for-agent
Type: task
Blocked by: 01

Spec: "Fuzzy file search", "Unreal assets", "Memory use". Decided 2026-12-01/02.

## Acceptance

- Ctrl+P (configurable `quick_open`) opens a quick picker reusing the command palette component (`Picker.svelte` / `Palette.svelte`).
- Matching in Rust with `nucleo` on the relative path, over the ticket 01 fuzzy list; max 50 results; recently opened files ranked first (recent list per project, in project state).
- `nucleo` items built when the picker opens, freed when it closes.
- `path:42` opens the file at line 42.
- First use triggers the walk; the picker shows a "Indexing files…" state until the list is ready, then results.
- `*.uasset` / `*.umap` absent by default (fuzzy exclude globs setting).
- Tests: query parsing (`path:42`, `path:` with no number), recent-first ranking.
- Manual check on Powerz: results, response time, RAM after use (compare with the ticket 01 measure).
