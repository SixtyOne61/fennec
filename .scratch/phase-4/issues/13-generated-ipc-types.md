# IPC types generated from Rust

Status: done
Type: task
Blocked by: 12

Audit §4. `app/src/lib/ipc.ts` (about 480 lines) mirrors by hand the Rust types of about 60 commands and of `UiEvent`; nothing catches a drift.

## Acceptance

- The TypeScript types of command payloads, results and `UiEvent` are generated from the Rust types (`ts-rs`, or `tauri-specta` if it is stable for Tauri 2 at the time: pick one and say why in the ticket answer) into `app/src/lib/bindings/`, committed.
- A Rust test regenerates them and fails when the committed files differ, so CI catches a drift.
- `ipc.ts` keeps the `api` wrapper (function names unchanged for the components) but uses the generated types; hand-written interfaces that mirror Rust types are removed.
- Generation adds no runtime dependency to the release binary (dev-dependency or feature used by tests only).
- `npm run check` passes with no `any` introduced.

## Answer

Done on 2026-12-05.

- **`ts-rs` 12, not `tauri-specta`.** `tauri-specta` is still a release candidate (`2.0.0-rc.29`). It also needs `specta::Type` on every type and `#[specta::specta]` on every command, which would put `specta` in the release binary and change how the commands are registered. `ts-rs` only derives on the types, so it can be switched off entirely outside tests.
- No runtime dependency: `ts-rs = "12"` in the workspace. Each crate that owns IPC types (`fennec-core`, `-diagnostics`, `-settings`, `-files`, `-index`, `-ai`, `-unreal`) has a `ts` feature (`dep:ts-rs`) and `#[cfg_attr(feature = "ts", derive(ts_rs::TS))]`. The app's own types use `#[cfg_attr(test, derive(ts_rs::TS))]`. `ts-rs` and the `ts` features are dev-dependencies of `fennec-app` only. Checked with `cargo tree -p fennec-app -e normal`: no `ts-rs`.
- `app/src-tauri/src/bindings.rs`: `bindings_are_up_to_date` exports the root types (`UiEvent`, `Bootstrap`, `OpenedProject`, `Settings`, `Layout`, the index / search / AI / hand-off payloads, ...) and their dependencies into a temp folder, with `large_int = number`. It then compares the result, file by file and ignoring CRLF, with `app/src/lib/bindings/` (67 files, committed). A changed, missing or extra file fails the test with the command to regenerate: `FENNEC_UPDATE_BINDINGS=1 cargo test -p fennec-app bindings`. CI already runs `cargo test --workspace`.
- Where the Rust type is looser than the wire format, the Rust side says so for TypeScript:
  - `Line.l` (a `char`), `FileChange.kind` and `ExplainEvent::Error.code` (`&'static str`) get their unions;
  - the JSON maps of settings and modules become `Record<string, unknown>`;
  - fields skipped when empty are optional (`Line.c`/`p`, `IndexStatus.engine`, `SemanticStatus.etaSeconds`/`error`, `SettingField.hidden`).
  `SymbolKind` now derives `Serialize` under its stored names, with a test that `serde` and `as_str` agree. `IndexSymbol.kind` and `OutlineView.kind` use it instead of `&'static str` (same JSON).
- `ipc.ts`: the `api` object is unchanged, and so are its function names. Every hand-written interface that mirrored Rust is gone: they are imported and re-exported from `./bindings/`, under the old names where the Rust name differs (`FileGoto`, `SearchQuery`, `AiFeature`, `AiInstallStatus`, `AiRuntimeState`, `ExplainKind`, `IncludeRef`, `OutlineRow`). `fileTree.ts` re-exports the generated `TreeEntry` and `FileChange`.
- What the generated types changed in the frontend:
  - `layout.ts` `toSaved` returns `Omit<Layout, "viewerTabs" | "activeViewerTab">`: the tabs are added by `toSavedTabs`, as before. The generated `Layout` has every field, because Rust always sends them all.
  - Some unions are wider than before. `Action` has `run`, and the settings' `language`, `theme` and `accent` are `string`, since that is what Rust holds.
- Checks: `npm run check` with 0 errors and 0 warnings, and no `any`; `npm test` with 356 tests; `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` passes.
- Not done: one `ts-rs` type serves both directions. Inputs that Rust fills with `serde(default)` (e.g. `QueryArgs.includeEngine`, the `Layout` fields) are required in TypeScript, which is stricter than the wire format. The frontend already sends them all. No manual run in the app.
