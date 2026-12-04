# Explain a selection and engine headers; default shortcut; copy answer

Status: ready-for-agent
Type: task

Audit §5. Explanations cover a symbol, a file and an error. Missing: the most natural gesture, explaining selected lines; engine headers (the backend reads project files only, `crates/fennec-ai/src/explain/project.rs` and `app/src/lib/explainEntries.ts`), although understanding engine APIs is a daily need on Unreal; a default shortcut; copying the answer.

## Acceptance

- New target `Target::Selection { file, start_line, end_line }` (and `TargetKind::Selection`): context = the selected lines, numbered, widened to whole lines, cut to the budget, plus the declarations of the project (and engine, when attached) types and functions named in it, as the error context does. Prompts (en, fr) get an instruction for it ("explain these lines in their context").
- The viewer context menu shows "Explain the selection" when the selection is not empty (first item), otherwise "Explain this symbol" / "Explain this file" as today. The palette command `explain_symbol` explains the selection when there is one.
- Engine headers: files under the root of the attached engine index (read-only) can be explained as symbol, file or selection. Context paths are written `Engine/...` so `file:line` links in the answer resolve and open the engine file in the viewer.
- Default shortcut `Ctrl+Alt+E` for `explain_symbol` (configurable like the others); check it does not clash with existing defaults.
- The AI panel gets a "Copy" button (answer as Markdown) when an answer is shown.
- Tests: selection context (numbering, widening, budget, declarations), engine paths accepted and project-escape paths still refused (`..`), `viewerTargets` for selection and engine files, keybinding default.
