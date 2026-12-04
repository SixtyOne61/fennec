# Explain a selection and engine headers; default shortcut; copy answer

Status: done
Type: task

Audit §5. Explanations cover a symbol, a file and an error. Missing: the most natural gesture, explaining selected lines; engine headers (the backend reads project files only, `crates/fennec-ai/src/explain/project.rs` and `app/src/lib/explainEntries.ts`), although understanding engine APIs is a daily need on Unreal; a default shortcut; copying the answer.

## Acceptance

- New target `Target::Selection { file, start_line, end_line }` (and `TargetKind::Selection`): context = the selected lines, numbered, widened to whole lines, cut to the budget, plus the declarations of the project (and engine, when attached) types and functions named in it, as the error context does. Prompts (en, fr) get an instruction for it ("explain these lines in their context").
- The viewer context menu shows "Explain the selection" when the selection is not empty (first item), otherwise "Explain this symbol" / "Explain this file" as today. The palette command `explain_symbol` explains the selection when there is one.
- Engine headers: files under the root of the attached engine index (read-only) can be explained as symbol, file or selection. Context paths are written `Engine/...` so `file:line` links in the answer resolve and open the engine file in the viewer.
- Default shortcut `Ctrl+Alt+E` for `explain_symbol` (configurable like the others); check it does not clash with existing defaults.
- The AI panel gets a "Copy" button (answer as Markdown) when an answer is shown.
- Tests: selection context (numbering, widening, budget, declarations), engine paths accepted and project-escape paths still refused (`..`), `viewerTargets` for selection and engine files, keybinding default.

## Answer

Done on 2026-12-04.

- `fennec-ai::explain`: `Target::Selection { file, start_line, end_line }` and `TargetKind::Selection`. The context is `Selection: file:a-b`, then `Inside: <definition> (kind), file:x-y` when a definition holds all the lines, then the lines numbered (the range is put in order, clamped to the file, and cut to 75 % of the budget), then the declarations of the types and functions they name: the project's first, then the engine's when the headers are attached. An empty range (past the end, only blank lines) is `ContextError::Empty`, a missing file `NoFile`. Prompts (en, fr): "Explain these lines in their context: …", "Explique ces lignes dans leur contexte: …".
- Engine headers: `ProjectCode` takes the engine index attached to the project index. A path is read from the project first; an `Engine/...` path not in the project is read under the engine root (the folder that contains `Engine/`, which is how the engine index writes its paths), and `symbols_in_file` falls back to the engine index for it. `..`, roots and drives are still refused (`file_path`, tested on both roots). A symbol of an engine file gets engine declarations too; the error context still looks up the project only (unchanged).
- IPC: `ExplainTarget` gets `{ kind: "selection", file, startLine, endLine }`; `file` may be `Engine/...` in every target. The `started` event carries `engineRoot` (or `null`); the panel keeps it and opens `Engine/...` citations there (`citationPath`), other citations under the project as before. No new command.
- Frontend: `viewerTargets(root, path, line, { selection, engine })` returns the selection first, then the symbol (C++/C#) and the file. `explainFile` names an engine file opened in the viewer by its `Engine/Source/...` or `Engine/Plugins/...` tail, only while the engine headers are attached (`app.index.engine`); the backend then checks it exists under the attached engine root. `selectedLines` widens a CodeMirror selection to whole lines (a selection ending at the start of a line does not take that line). The viewer menu shows "Explain the selection" first (Copy right after it), then "Explain this symbol", "Explain this file". `ViewerCursor` carries the selection, so `explain_symbol` (palette label now "Explain the selection or this symbol") explains the selection when there is one.
- Shortcut: `explain_symbol` defaults to `Ctrl+Alt+E`; a settings test checks that no two default actions share a key. Windows reports AltGr as Ctrl+Alt, and AltGr+E is € on French keyboards: the global key handler now lets an AltGr character through when the focus is in a text field (`typesAltGrCharacter`, `isTextField` in `keys.ts`), so typing € in the search box does not start an explanation. The viewer is read-only (not a text field), so the shortcut works there on any layout.
- AI panel: a Copy button in the header while there is answer text (also while it streams), copying `**title**` then the answer as Markdown (`answerMarkdown`).
- Tests: Rust (selection numbering, order and clamping, empty and missing, budget with declarations kept, engine declarations after the project's, engine header as file/symbol/selection, `is_engine_file`, `file_path` with engine paths and escapes, selection prompts, default key); vitest (`viewerTargets` for selection and engine files, `explainFile`, `selectedLines`, `targetTitle` of a selection, `engineRoot` kept, `citationPath`, `answerMarkdown`, AltGr detection, text fields).
- For tickets 10 and 11: `Target` stays a plain enum built by `explain::build`; a new kind is a variant, a `TargetKind`, a builder function and a prompt instruction. `Context` is unchanged (`kind`, `title`, `text`, `truncated`). Engine roots stay out of `Context`: the command reads them from the index.
- Not done: no manual run in the app with a real model (checks and tests only).
