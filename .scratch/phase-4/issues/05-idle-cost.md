# Idle cost: blocking event bus, adaptive log tail and editor monitor, AI code split

Status: ready-for-agent
Type: task

Audit §3.3 and §4. Small wake-ups that cost nothing alone but add up in an app whose point is to use as little as possible.

## Acceptance

- **Event bus** (`app/src-tauri/src/events.rs`, `pump`): blocks on `recv()` while nothing is pending; uses `recv_timeout` only for the time left before the next flush while events wait. Batching every 50 ms is unchanged. Test: no flush and no busy loop while idle (e.g. the pump returns on disconnect without ticking), batching unchanged.
- **Editor log tail** (`crates/fennec-unreal/src/log_tail.rs`, used at 250 ms by `session.rs`): polls at 250 ms while the editor runs or the file changed in the last 10 s, at 1 s otherwise. The tail takes its interval from a shared value the editor monitor can update, or decides alone from file activity; either way a new session is still detected.
- **Editor monitor** (`Session::start_monitor`, every 2 s): every 2 s while an editor of the project runs, every 4 s otherwise.
- **Frontend, ADR-0002**: `src/lib/ai.svelte.ts` is no longer statically imported by `StatusBar.svelte` and `modules/ai/AiOptionStatus.svelte` (Vite reports `INEFFECTIVE_DYNAMIC_IMPORT`): move what they need (`stopAiServers`...) to a neutral module or import it dynamically, so the AI module code is not loaded while the module is off.
- `npm run build` fails on `INEFFECTIVE_DYNAMIC_IMPORT` warnings (Vite/Rolldown `onwarn` or `onLog`), so the rule holds in CI.
- `docs/architecture.md` updated (bus, log polling).
