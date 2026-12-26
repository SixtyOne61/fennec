# Open files reliably from outside, and show what an agent changes

Status: ready-for-human

- `--project <path>`, several files per command, column 0 accepted.
- A file outside the project (engine header) opens in the window of the project asked for.
- Files asked for while a window loads are not lost, and do not open a second window.
- The viewer follows the file on disk.

## Answer

Files wait in a queue per window (`AppCore::pending_goto`) that the window takes with `take_gotos` once its project is open, then on each `open-at` event. `AppCore::opening` lets a second request find a window that is still loading. The viewer reads its file again on a watcher event, on window focus and on a jump, and replaces only what changed (`textChange.ts`).

Left: two launches at the very same instant, with no Fennec running, can still race in `tauri-plugin-single-instance` 2.4.5; fixed in 2.5.5, which needs Tauri 2.12.
