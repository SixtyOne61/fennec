# Close project: distinct control and confirmation while something runs

Status: done
Type: task
Blocked by: 01

Audit A9 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

The toolbar's ✕ (`components/Toolbar.svelte`, `closeProject`) closes the project. It sits right under the window's own ✕ (native decorations), which quits the app: two identical icons, two meanings, stacked. Closing the project kills the running build and ends the debug session, the editor launched under the debugger included (`build_close`, `debug_close` in `app/src-tauri/src/session/`), with no confirmation.

## Acceptance

- The toolbar control no longer uses the ✕ icon: use a distinct existing icon from `components/Icon.svelte` (or add a simple "close folder" one in the same style), keep the tooltip "Close project", and add the command to the palette if it is not there (`close_project`, no default shortcut).
- When a build, a Run started by Fennec, a Play being launched or a debug session exists, closing the project first asks for confirmation (in-app modal registered in the overlay stack of ticket 01, not the native `ask` dialog), saying what will stop: "The build will be stopped", "The debug session will end (the editor launched under the debugger will close)" / "will be detached" for an attached session, "The game / editor started by Fennec keeps running" if that is what the backend does (check `build_close`: the run is forgotten, not killed). Buttons: "Close project" (danger) and "Cancel"; Escape cancels.
- Nothing running: closes at once, as today.
- Pure function listing what would stop, with vitest tests.
- Locales en / fr.
- Frontend only (read the backend to word the message exactly).

## Notes

- Check by hand afterwards: start a debug session, click the close control: the dialog explains; cancel keeps everything.

## Comments

**Done (2026-12-11).**

- `app/src/lib/closeProject.ts` (+ `closeProject.test.ts`): `closeEffects(state)` → `build` | `launch` | `debugLaunched` | `debugAttached` | `runKept`, worded from the backend: `build_close` kills the build and forgets the run (a running game or editor is left alone), `debug_close` terminates a launched debuggee and detaches an attached one.
- `actions.svelte.ts`: `requestCloseProject()` opens the `closeProject` modal when `closeEffects` is not empty, else closes at once; new palette command `close_project` (no default shortcut, enabled with a project or a folder).
- `components/CloseProjectDialog.svelte`: a modal of the overlay stack (`app.modal.kind === "closeProject"`, so Escape and the backdrop cancel); the list is live; "Cancel" is focused, "Close project" is the danger button.
- `Icon.svelte`: new `folder-close` icon (a folder with an arrow leaving it) in place of ✕ in the toolbar; the tooltip stays "Close project".
- Locales en / fr (`closeProject.*`, `action.close_project`).

To check by hand: start a debug session, click the folder icon: the dialog says the session will end and the editor will close; Cancel and Escape keep everything; Close project closes. Same with an attached session (says "detached"), a build, a Play without debugger (says the game / editor keeps running). Nothing running: closes at once. Palette → "Close project".
