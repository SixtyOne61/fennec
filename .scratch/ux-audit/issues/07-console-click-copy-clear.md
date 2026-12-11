# Console click vs selection, one copy feedback, consistent Clear

Status: ready-for-agent
Type: task

Audit A7, A10, A11 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- **Click vs selection**: `Problems.svelte` (`onRowClick`) ignores a click that ends a text selection; `Console.svelte` (`clickLine`) does not, so selecting an error line to copy it opens the file, or switches to Problems when the line has no location.
- **Copy feedback**: a toast for Problems copies (repeating the whole copied text), the call stack, a local's value, the agent context; nothing for the console's copy button (which copies only the **filtered** lines without saying so), the file tree's paths, a viewer tab's path, the viewer's Copy, the AI answer's Copy.
- **Clear**: the console's Clear empties the local display only and is disabled when empty; the problems from those lines stay. Problems' Clear empties the backend list, is always enabled (even with nothing), with no undo.

## Acceptance

- `Console.svelte`: a click that ends a non-empty text selection does nothing (same guard as Problems).
- **One copy feedback**: a shared helper (e.g. `lib/clipboard.ts`: `copyText(text, { anchor? })`) writes to the clipboard, and on success gives a short inline confirmation where the copy was triggered (the button's icon turns into a check for ~1 s, or a small "Copied" tooltip near a context-menu position); no toast. On failure, one error toast. Every clipboard write in `app/src` goes through it: `Console.svelte`, `FileTree.svelte`, `FileViewer.svelte`, `Problems.svelte`, `lib/agentActions.ts`, `lib/debug.svelte.ts` (stack, value), `lib/explain.svelte.ts`.
- The console's copy button says what it copies: tooltip / label "Copy visible lines" (en) / "Copier les lignes visibles" (fr), with the count.
- **Clear**: Problems' Clear is disabled when the list (for the current source filter) is empty. The console's Clear tooltip says the problems are kept.
- Unused locale keys (`problems.copied`, `debug.stack.copied`, `debug.locals.copied`, `agent.copied`…) are removed if nothing uses them anymore.
- Tests (vitest) for the helper (success, failure) with a mocked clipboard.
- Frontend only.

## Notes

- Check by hand afterwards: select part of a red console line: no navigation; copy from each place listed: same feedback everywhere.
