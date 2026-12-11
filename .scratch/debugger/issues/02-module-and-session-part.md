# Module `debug`, crate `fennec-debug`, the session part

Status: done
Type: task
Blocked by: 01

## Acceptance

- Module `debug` (manifest, ADR-0002): name "Debugger", off by default, Windows only, available for Unreal projects (hidden for .NET and plain folders in this phase). Settings: `stop_on_ensure` (default on; off = the host continues automatically after an Unreal ensure's debug break), `ms_symbol_server` (default off), `extra_natvis` (list of `.natvis` paths, empty).
- Turned off, it contributes nothing: no frontend code loaded, no state but nothing allocated; turned on, it holds only the breakpoint list until a session starts.
- `fennec-debug` gets a DAP client: framing, request ids, responses matched to requests, events forwarded, a timeout per request, the host started through `fennec-runner` (job, killed with Fennec) and ended at the session end.
- Session part `app/src-tauri/src/session/debug.rs` (own lock, rules of `session/mod.rs`): owns the debug session (none / starting / running / paused / ending), the host, the breakpoints; never holds its lock while calling out. A build cannot start while a debug session runs (same rule as Play).
- Events to the UI over the event bus: session state, stop (thread, reason, description), breakpoints changed, host output lines (to a "Debug" console pane), session ended (exit code or detach). IPC types generated with `ts-rs`.
- If the host dies, the session ends with an error toast; a launched debuggee dies with it (job), an attached one keeps running.
- Tests: client framing and partial reads, request/response matching, timeout, host death mid-request, state transitions.

## Comments

## Answer

Done. Described in `docs/architecture.md` ("Debug sessions"); no new ADR (the decisions are ADR-0012's).

- **Module** `fennec_debug::module`: `DebugModule` ("Debugger", `modules.debug.*`), off by default, no dependency, registered in `AppCore` under `cfg(windows)` only. Settings: `stop_on_ensure` (bool, on), `ms_symbol_server` (bool, off), `extra_natvis` (**text, paths separated by `;`**: the settings schema has no list kind; `natvis_list` / `DebugOptions::extra_natvis` give the `Vec<PathBuf>`). `fennec-debug` is now a normal dependency of the app (its host part stays `cfg(windows)`).
- **`fennec-runner`**: new `spawn_piped` (own job like `spawn`, stdin/stdout handed to the caller, stderr discarded, `on_exit(code, killed)`), 2 tests.
- **DAP client** `fennec_debug::client`: request ids, responses matched by `request_seq`, `success: false` → `ClientError::Failed(message)`, timeout per request (`timeout_for`: launch/attach 90 s, setBreakpoints/stack/variables 60 s, disconnect/terminate 20 s, else 15 s; a late answer is dropped), events forwarded in order on the reader thread, then one `Incoming::Closed`; host gone → every waiting request and every later one fails with `Closed` at once. `close_input()` ends the host's stdin. `fennec_debug::adapter`: `host_command(exe)` (`<exe> debug-host`, no window, kill on exit) and `Adapter::start` (runner + client).
- **Pure parts**: `session::Phase::next(Step)` (none / starting / running / paused / ending; one session at a time, a stop before the `configurationDone` answer pauses, stops and resumes ignored while ending, any phase can end), `HostEvent::parse`, `output_lines`; `breakpoints::Breakpoints` (by file, compared like the host: case and `/` `\`; `request` per file, `answered` binds in order and ignores an answer for lines changed meanwhile, `changed` follows `breakpoint` events by id, `unbind_all` at the end).
- **Session part** `app/src-tauri/src/session/debug.rs` (own lock, never held while calling out; a generation per session so callbacks of an earlier one are ignored). `debug_start(DebugTarget)` (Launch {program, args, cwd, env} / Attach {processId}; refused if the module is off, the project is not Unreal or a session exists) → host → `initialize`, `launch`/`attach` (with `msSymbolServer`), `setBreakpoints` per file, `configurationDone`, on a thread. `debug_stop` (Stop / Detach): `disconnect` (`terminateDebuggee` only when launched), stdin closed, kill after 5 s. The session ends in one place, when the host process has exited; an unexpected exit or a closed output is an error (`debugEnded.error`, error toast in the frontend). `debug_set_breakpoints(path, lines)` sends at once during a session. Closing the project and turning the module off stop the session and forget the breakpoints (`close_debug` in the `Parts` close order, before `close_build`).
- **Build rule**: `build()` with a session running → notice `notice.debugSessionActive`, `Blocked` (with the editor running it goes through Live Coding first, as for Play); `play()` brings the editor to the front, else the same notice.
- **IPC** (`ts-rs`): `UiEvent::DebugState {phase, attached}`, `DebugStopped {threadId, reason, description, text}`, `DebugBreakpoints {file}`, `DebugEnded {exitCode, detached, error}`, `Pane::Debug` for output lines; `DebugTarget`, `DebugStatus`, `DebugPhase`, `DebugFileBreakpoints`, `DebugBreakpoint`. Commands `debug_status`, `debug_start`, `debug_stop`, `debug_set_breakpoints` (`api.debug.*`).
- **Frontend**: "Debug" console tab (Unreal + module on, `tabsFor(provider, debug)`, own level filter, live dot while a session exists, switches to it on start like a process); `lib/debug.svelte.ts` + `lib/debugState.ts` (pure reducer) loaded with `import()` only when the module is on (at boot or when checked in Settings; unchecking leaves the Debug tab). en/fr strings.
- **Found and fixed in the host (ticket 01)**: stdin closing while the target ran never ended the session: `run_slice` saw the closed channel on every slice, queued another `disconnect` and returned before asking for the break-in (endless loop, growing queue). Now the end is queued once (`input_ended`) and the target waited on as usual.
- **Tests**: client (framing with byte-by-byte reads, out-of-order answers, failed response, timeout and late answer, adapter dying mid-request, close_input, bad messages and reverse requests skipped), phases, host events, breakpoints, module settings, launch/attach requests; integration `tests/adapter.rs` through the runner: a session via the client then the host killed takes the launched process (job), and closing stdin ends the host and its launched process; vitest for the reducer, tabs and layout. All checks of the definition of done pass. One full `cargo test --workspace` run showed a failure I could not reproduce in four more runs (output not kept).

Left / for later tickets:
- No UI starts a session yet: `debug_start` takes a `DebugTarget`; ticket 04 builds the Launch from the Play spec, ticket 08 the Attach picker.
- `stop_on_ensure` is only a setting (ensure detection and auto-continue: ticket 05); `extra_natvis` is read by nobody yet (ticket 07).
- Breakpoints are in memory only, by absolute path (persistence, gutter, F9: ticket 03).
- A debug session does not pause the semantic pipeline or unload the models like Play does: ticket 04 should treat Debug as a Play (`run_changed`).
- The `process` event's pid is not kept (04/08 may need it for the editor monitor / focus).

