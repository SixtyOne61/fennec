# ADR-0011: The external agent hand-off is one way, its context goes in a file, and no shell reads the command

Status: accepted (2026-12-04)

## Context

Writing code stays in an external agent (Claude Code, Codex CLI or another). Fennec already builds a good context for its local model (`explain::build`: the code of a symbol, a selection or an error, plus the declarations it uses). Handing that context to the user's agent saves a copy and paste, but Fennec must not embed, drive or depend on the agent, and the context is untrusted text: log lines and code full of `"`, `&`, `|`, `%`, `^` and newlines. The project root and file paths come from the user's disk and may hold `&`, `^`, `%`, `;`, `(`, `'` too. The usual Windows ways to open a command in a new window re-parse their command line: `cmd /c start` is a shell, and `wt.exe` splits its arguments on `;` and joins them again with naive quoting before `CreateProcess`, which hands a `.cmd` program (the npm shims of `claude` and `codex`) to `cmd.exe`.

## Decision

- **One way.** The hand-off writes the context to `%TEMP%\fennec\context-<project hash>-<time>-<n>.md` (a short header, then the context in a code fence longer than any backtick run in it), opens the configured agent in a new terminal at the project root, and stops. Fennec never reads the agent's output, waits for it or keeps it in a job. The same Markdown is what "Copy context" puts on the clipboard.
- **Only paths and numbers on the command line.** The template (a preset or Settings > General > "External agent" > Custom) is split into arguments once, by Fennec (`split_template`: whitespace, double quotes, `""` for a quote, backslashes literal). `{contextFile}`, `{root}`, `{file}` and `{line}` are then replaced inside each argument in one pass, never rescanned or split again. `{file}` is an existing file of the project or of the attached engine; the context text never goes on a command line.
- **No shell.** The program is looked up by Fennec on `PATH` with the startable `PATHEXT` extensions (`.com`, `.exe`, `.bat`, `.cmd`), and started with `CreateProcess` through Rust's `Command`, which quotes each argument for the C runtime and, for a `.cmd`/`.bat`, escapes it for `cmd.exe` (`%`, `^`, `&`, quotes) or refuses it (a newline). A batch file whose own path holds `%` or `^` is refused (that path is not escaped, and Rust's `Command` refuses `^` in it since 1.101).
- **Windows Terminal only when nothing can change on the way.** `wt.exe -d <root> <program> <args>` is used when it is installed and the program path, the root and every argument are made of letters, digits, spaces and `\/:._-+@#~'[]{}$`, with no trailing backslash after a space, and a batch program has no space in its path. Anything else (an `R&D` folder, a `%` in `%TEMP%`, a custom argument with `;`) opens the program directly in a new console window (`CREATE_NEW_CONSOLE`), never through `cmd /c start`.
- **Off by default.** Preset `none`: no button. "Copy context" is offered whenever the project has its index, agent or not.
- **Files are short-lived.** A project's context files are deleted when it closes (the file name carries the hash of its root); at startup, those older than 24 h are.

## Consequences

- No injection through the context or through paths: the context is in a file, the paths reach the agent byte for byte as single arguments. Tests run a `.cmd` from a folder named `x & y (1) ;'!` with a root holding `%PATH%` and arguments that would create files if a shell read them.
- With an unusual root or `%TEMP%`, the agent opens in a plain console window instead of Windows Terminal; it still works.
- A debug build (console subsystem) passes its own console handles to a new console, so the agent writes to the developer's terminal; release builds have none and the new console gets its own.
- `wt.exe`'s parsing is checked against its documented behaviour, not run in the tests (it would open windows).
- Deleting a project's files when it closes may remove a file an agent has not read yet; agents read the file when they start.
