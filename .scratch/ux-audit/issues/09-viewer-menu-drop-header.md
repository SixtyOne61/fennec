# Viewer: Fennec's own context menu always; dropped source files open in the viewer; live position in the header

Status: done
Type: task

Audit A13, A14, A15 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- **Context menu** (`components/FileViewer.svelte`, `openCodeMenu`): with no `ai` module, no external agent and no `debug` module, `items.length === 0`, so the **WebView2 native menu** shows (Back, Refresh, Save as, Print… depending on the build: Refresh reloads the whole UI). With a module on, Fennec's menu shows, without "Select all". The right-click changes nature with the configuration.
- **Drag and drop** (`openPath` in `lib/actions.svelte.ts`): when a project is open, any dropped path goes to `api.openInNewWindow`. Dropping a `.cpp` of the open project opens another window instead of showing it in the viewer, unlike `fennec <file>:<line>`, which opens it in the running window.
- **Header**: the viewer's path bar shows `path:line` of the **opening** (`target.line`), not the current position; it is wrong as soon as one scrolls or clicks elsewhere.
- **Naming**: `toggle_problems` (Ctrl+Shift+M, "Toggle Problems") never hides anything: it only shows Problems.

## Acceptance

- The code area always shows Fennec's menu: Copy (when text is selected), Select all, Go to definition (when the index is on), the explain / agent / context items as today, Toggle breakpoint as today, Copy path, Open in external editor. The native WebView2 context menu is disabled everywhere in the app except in text inputs (check how Tauri 2 / WebView2 exposes it: a `contextmenu` handler at the document level that prevents the default outside inputs is enough if no config option exists).
- Dropping files: a **file** under the open project's (or plain folder's) root opens in the viewer (`navigate`), several files open several tabs; a folder, a project file or a path outside the root keeps today's behaviour (new window). No window open: unchanged.
- Header: shows the cursor's current line (`path:line`), updated on cursor moves (a cheap CodeMirror update listener; no work per scroll frame).
- `toggle_problems`: pressing it while Problems is shown goes back to the previously shown bottom tab; the label becomes accurate in en / fr.
- Tests (vitest) for the drop rule (pure: root, path → viewer / new window) and the toggle rule.
- Frontend only, unless disabling the native menu needs a Tauri config change.

## Notes

- Check by hand afterwards: all modules off, right-click in code; drop a `.h` from Explorer on the window; move the cursor and watch the header; Ctrl+Shift+M twice.

## Comments

Done (frontend only, no Tauri config change). The native menu is refused by a window-level `contextmenu` handler in `App.svelte`, except in text fields (`isTextField`: inputs, text areas, editable content), so the viewer's find bar keeps it. Drop rule in `lib/drop.ts`; a dropped path is known to be a file from its folder's listing (`files_list_folder`), and one missing from it keeps the new window. With several paths, the files open as tabs and the first other path opens one new window. `toggleProblemsTab` in `lib/tabs.ts`, the last console tab tracked by `BottomPanel`. Header: CodeMirror update listener on selection changes; "Open in external editor" opens at that line too.

Known side effect: selectable text outside inputs (Console, AI panel) loses the native "Copy" entry; Ctrl+C still works.
