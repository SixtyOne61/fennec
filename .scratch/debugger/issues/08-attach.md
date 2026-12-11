# Attach to a process, detach

Status: done
Type: task
Blocked by: 05

## Acceptance

- Palette "Attach to process…" and an item in the Debug button's menu: a picker of processes of the current user, `UnrealEditor*.exe` and processes that loaded a DLL from the project's `Binaries/` first (then the rest, fuzzy filter), with PID and window title.
- Attach sends the breakpoints and binds them in the loaded modules; the session then behaves as a launched one, except Stop becomes **Detach** (Shift+F5): the process keeps running.
- The process is never killed by Fennec: not on Detach, not on project close or Fennec exit, not if the host crashes (kill-on-exit off, ticket 01).
- An elevated process or one of another user: a clear error ("run Fennec as administrator to debug this process"), no crash.
- Engine symbols notice (ticket 04) also for attach, when the process is an `UnrealEditor` of a known engine.
- Tests: process list ordering, detach path never calls terminate, error mapping for access denied.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Attach to a process"; "Debug sessions" / "Debug action" touched); GLOSSARY gets "Attach / Detach". No new ADR (ADR-0012 already says "never touch what Fennec did not start").

- **Process list** `fennec_debug::attach` (pure + `cfg(windows)`): `processes(root)` lists the current user's processes (`WTSEnumerateProcessesEx`, user SID compared with Fennec's: elevated processes of the user are listed, other users' and services are not), with executable path (`QueryFullProcessImageName`), the first visible unowned window's title, and `loads_project` (a module snapshot finds a module in a `Binaries` folder of the project or of a plugin; programs under `%SystemRoot%` are not scanned); Fennec itself is left out. `order`: the project's code (editor, then game), the other editors (`UnrealEditor*.exe`, `UE4Editor*.exe`), then the rest, by name then pid.
- **Fennec side**: commands `debug_processes` (async, `spawn_blocking`) and `debug_attach(pid)`; IPC `DebugProcess {pid, name, path, title, editor, project}`. `debug_attach` refuses with `notice.debugBusy` while a session exists, checks the engine symbols when the process is an Unreal editor of the project's engine or a registered one (`fennec_unreal::engine::engine_of_executable`, then the same once-per-project notice as Debug), then `debug_start(Attach)`.
- **UI**: palette "Attach to process…" (`debug_attach`, configurable, no default key); the Debug button is now a split button whose menu has "Attach to process…"; the "editor of this project is already open" notice of Debug now offers "Attach to process…" instead of "Focus editor". The picker (`modules/debug/AttachPicker.svelte`, its own chunk, loaded only while open) reuses `QuickPicker`: name, "this project" / "editor" tag, window title, PID; filtered by name, title or PID digits (`lib/debugAttach.ts`), the first groups staying first. During an attached session the toolbar's Stop reads **Detach** (tooltip: the process keeps running), and so does the palette's Stop (`app.debugAttached`).
- **Never killed**: Fennec's `disconnect` carries `terminateDebuggee: launched` (`disconnect_arguments`), for every end it asks for; the host now refuses to kill an attached process whatever it is asked (`attach::kills_debuggee`, for `disconnect` and `terminate`), on top of kill-on-exit off (ticket 01) for a host that dies.
- **Access denied**: the host appends the HRESULT to the attach error (the text is localized, e.g. "Accès refusé." here); `AttachError::from_message` recognises `0x80070005`, `0x800702E4`, `0xC0000022` / `0xD0000022`; `start_failure` turns it into "access denied: run Fennec as administrator to debug this process" in the Debug console and `debugEnded.accessDenied`, which the frontend shows as a translated error toast. No crash: the session simply ends.
- **Tests**: Rust — process ordering, editor names, project modules (plugins, other case / slashes, `\\?\`, a sibling folder), error mapping (FR message, other codes), `kills_debuggee` (attached never), `disconnect_arguments`, `start_failure` (attach only), `DebugProcess` view, `engine_of_executable`; on Windows, the real list (a child `cmd.exe` is there, Fennec's test process is not) and a copy of `cmd.exe` run from `<tmp>\Binaries\Win64` marked as the project's. Host integration — an attached process survives `terminate` and `disconnect {terminateDebuggee: true}`; attaching to the fixture after giving it a DACL that denies debugging answers an error mapped to access denied (skipped when the tests run elevated: DbgEng enables the debug privilege). Vitest — filter/groups/subsequence/PID, `endedError` for a denied attach. All checks of the definition of done pass (fmt, clippy `-D warnings`, `cargo test --workspace`, `npm run check`, `npm test` 401 tests, `npm run build`: `AttachPicker` is its own chunk, no ineffective dynamic import).

Left / for later tickets:
- Not checked by hand in the running app (ticket 10): the picker's look and speed with many processes (one module snapshot per user process), attaching to a real `UnrealEditor` (breakpoints bound in the already loaded game DLLs, Detach leaving it running), the symbols notice on attach, the Debug split button.
- Not tested against a real elevated process (it needs a UAC prompt): the DACL fixture gives the same `E_ACCESSDENIED` from `AttachProcess`.
- A process already under another debugger (Visual Studio) fails with the host's own message, not a dedicated one.
- Attaching to the editor that Play started is allowed: Stop then still stops Play (kills that editor) and detaches; the label stays "Stop" in that case.
