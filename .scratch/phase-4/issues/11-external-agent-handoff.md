# Hand-off to an external agent, and copy context

Status: ready-for-agent
Type: task
Blocked by: 07

Audit §2, openings 3 and 4. A hand-off, not an integration: Fennec writes the context to a file, launches the configured agent in a new terminal, and stops there. It never reads or shows the agent's answer and never depends on it.

## Acceptance

- Setting General > "External agent", off by default: preset `none` | `claude` (Claude Code) | `codex` (Codex CLI) | `custom`, and a command template for `custom`. Presets: `claude "Read {contextFile} and help me with it."`, `codex "Read {contextFile} and help me with it."`. Placeholders: `{contextFile}`, `{root}`, `{file}`, `{line}`.
- Button "Ask the external agent" next to the local ✨ on console error lines and Problems rows, and an item in the viewer context menu for a selection or a symbol (targets of ticket 07). Shown only when a preset is set.
- On click: the context is built with `explain::build` (same targets, same budget), written to `%TEMP%\fennec\context-<id>.md` with a short header (project, target, Fennec version); then the command runs in a new terminal window at the project root: Windows Terminal (`wt.exe -d {root} ...`) when present, else a new console (`cmd /c start`).
- **Safety**: log or code text never goes on a command line. The template is split into arguments once; placeholders are substituted per argument with paths and numbers only; no shell interpretation of substituted values. Test it with a context full of `"`, `&`, `|`, `%`, `^` and newlines.
- Context files older than 24 h are deleted at startup, and a project's files when it closes.
- "Copy context" (clipboard, same Markdown) is available on the same entry points whether or not an agent is configured.
- Tests: template parsing and substitution, terminal command line built, file naming and clean-up.
