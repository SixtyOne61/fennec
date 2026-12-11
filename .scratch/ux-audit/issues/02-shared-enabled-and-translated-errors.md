# One `enabled()` for toolbar, menus, shortcuts and palette; translated backend errors

Status: ready-for-agent
Type: task

Audit A3 and A12 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

The toolbar, the menus, the keyboard and the palette each have their own idea of whether an action is possible:

| Case | Toolbar / menu | Keyboard / palette | Result |
|---|---|---|---|
| Build during a build | Build disabled (`Toolbar.svelte`) | Ctrl+Shift+B and Rebuild / Clean stay enabled (`actions.svelte.ts`: `enabled: hasProject`) | Raw English error toast "a build is already running" (`session/build.rs`) |
| Play during a Run (.NET) | Play replaced by Stop | F5 enabled (`canRun` ignores `run.running`) | Raw "already running" |
| Focus editor without an editor | Disabled in the ⋯ menu (`UnrealMenu.svelte`) | Enabled in the palette (`enabled: unreal`) | Useless call or error |
| Rebuild / Clean during a build | The ▾ menu items stay clickable | same | Same English error |

Backend errors reach the French UI in raw English through `showError` ("a build is already running", "already running", "the debug module is off", "no debug session is paused", "the debuggee went on", "debugging is available for Unreal projects", "close the editor and wait for the build to finish first", "binary file"…). Hard-coded English also exists in the UI: "N folders" in `modules/unreal/CleanDialog.svelte`.

## Acceptance

- `commands()` in `lib/actions.svelte.ts` is the only place that says whether an action is possible. Every toolbar button, split-menu item, Unreal menu item and debug control reads it (e.g. a `isEnabled(id)` helper) instead of its own condition. Conditions are fixed where they were wrong:
  - `build`, `rebuild`, `clean`: not while a build runs (and not while `app.launching`).
  - `play`, `run_without_build`: keep today's backend behaviour for Unreal (Play while the editor runs brings it to the front, which is useful), but not while a build of Fennec's runs or a Play is launching; for a non-Unreal project, not while a Run is running.
  - `unreal_focus_editor`: only while the editor runs.
  - `unreal_regenerate`, `unreal_deep_clean`: not while a build runs.
- Each command can give a **reason** when disabled (a translation key, e.g. `reason: () => "reason.buildRunning" | null`). The toolbar shows it in the disabled button's tooltip. Ticket 11 will show it in the palette; keep the shape simple and documented.
- A shortcut on a disabled action does nothing, as today (`runCommand`), so the backend guards are no longer reached in normal use. The backend guards stay.
- **Translated backend errors.** The commands reachable from normal use (build, play, stop, debug, attach, steps, open file, clean, regenerate, live coding) return errors the frontend can translate: either a stable key (as `notice` already does with `notice.*`), or a typed error enum exported through the generated IPC types (`ts-rs`, see `app/src/lib/bindings`). The frontend maps keys to `t()`; an unknown error still shows its raw text (it is a bug report, not a message). Keep the change minimal: only the strings listed above and any other `Err("…")` of those commands.
- `CleanDialog`: "N folders" goes through `t()` with a plural form.
- Tests: vitest for the enabled rules (pure functions over a small state object if needed) and the error-key mapping; Rust tests for the error keys if the backend changes shape.

## Notes

- Look at `pickAction` in `lib/keys.ts`: F5 is Continue while paused; do not change that.
- Check by hand afterwards: during a build, Ctrl+Shift+B, palette Rebuild, ▾ Clean do nothing and their tooltips say why; in French, an error during a debug step shows in French.
