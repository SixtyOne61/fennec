# IPC types generated from Rust

Status: ready-for-agent
Type: task
Blocked by: 12

Audit §4. `app/src/lib/ipc.ts` (about 480 lines) mirrors by hand the Rust types of about 60 commands and of `UiEvent`; nothing catches a drift.

## Acceptance

- The TypeScript types of command payloads, results and `UiEvent` are generated from the Rust types (`ts-rs`, or `tauri-specta` if it is stable for Tauri 2 at the time: pick one and say why in the ticket answer) into `app/src/lib/bindings/`, committed.
- A Rust test regenerates them and fails when the committed files differ, so CI catches a drift.
- `ipc.ts` keeps the `api` wrapper (function names unchanged for the components) but uses the generated types; hand-written interfaces that mirror Rust types are removed.
- Generation adds no runtime dependency to the release binary (dev-dependency or feature used by tests only).
- `npm run check` passes with no `any` introduced.
