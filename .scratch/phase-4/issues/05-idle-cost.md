# Idle cost: blocking event bus, adaptive log tail and editor monitor, AI code split

Status: done
Type: task

Audit §3.3 and §4. Small wake-ups that cost nothing alone but add up in an app whose point is to use as little as possible.

## Acceptance

- **Event bus** (`app/src-tauri/src/events.rs`, `pump`): blocks on `recv()` while nothing is pending; uses `recv_timeout` only for the time left before the next flush while events wait. Batching every 50 ms is unchanged. Test: no flush and no busy loop while idle (e.g. the pump returns on disconnect without ticking), batching unchanged.
- **Editor log tail** (`crates/fennec-unreal/src/log_tail.rs`, used at 250 ms by `session.rs`): polls at 250 ms while the editor runs or the file changed in the last 10 s, at 1 s otherwise. The tail takes its interval from a shared value the editor monitor can update, or decides alone from file activity; either way a new session is still detected.
- **Editor monitor** (`Session::start_monitor`, every 2 s): every 2 s while an editor of the project runs, every 4 s otherwise.
- **Frontend, ADR-0002**: `src/lib/ai.svelte.ts` is no longer statically imported by `StatusBar.svelte` and `modules/ai/AiOptionStatus.svelte` (Vite reports `INEFFECTIVE_DYNAMIC_IMPORT`): move what they need (`stopAiServers`...) to a neutral module or import it dynamically, so the AI module code is not loaded while the module is off.
- `npm run build` fails on `INEFFECTIVE_DYNAMIC_IMPORT` warnings (Vite/Rolldown `onwarn` or `onLog`), so the rule holds in CI.
- `docs/architecture.md` updated (bus, log polling).

## Answer

Done on 2026-12-04.

- **Event bus**: `pump` now delegates to `pump_with`, which blocks on `recv()` while nothing is pending and uses `recv_timeout` only for the time left before the next flush. With no window subscribed yet, events stay pending and delivery is retried every 50 ms (no busy loop). Batching unchanged. Tests: no flush while idle and return on disconnect; batching; bounded retries without a window.
- **Editor log tail**: `spawn_tail` takes a shared `editor_running` flag instead of an interval. `poll_interval` gives 250 ms while the flag is set or the file produced events in the last 10 s, 1 s otherwise, so a new session is still seen within a second. Test on `poll_interval`.
- **Editor monitor**: `monitor_interval`, 2 s while an editor runs, 4 s otherwise; it also sets the shared flag (`Session.editor_running`). Test.
- **Frontend**: `stopAiServers`, `downloadAi`, `cancelAiDownload` moved to `lib/aiActions.ts`; `StatusBar` and `AiOptionStatus` import that. `ai.svelte.ts` is now only imported with `import()`.
- **Build**: `vite.config.ts` `rollupOptions.onwarn` throws on `INEFFECTIVE_DYNAMIC_IMPORT`. Proved by temporarily importing `ai.svelte` statically in `StatusBar.svelte`: the build failed; reverted.
- `docs/architecture.md`: bus, build rule, idle polling.
- Left: the run tail (own `-abslog` file) shares the editor flag, so it polls fast whenever an editor runs; harmless.
