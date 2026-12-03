# Module `ai` and crate `fennec-ai`

Status: done
Type: task
Blocked by: 01

Spec: "Module `ai`". [ADR-0002](../../../docs/adr/0002-feature-modules.md).

## Acceptance

- New crate `crates/fennec-ai` in the workspace, depending on `fennec-index` and `fennec-files`.
- Module `ai` (default **disabled**, depends on `index`) with settings: `semantic_search` (bool), `explanations` (bool, hidden until 3b), `idle_unload_minutes` (default 5, 0 = never), `vram_margin_mb` (default 1536).
- Enabling `ai` while `index` is off is refused with a clear message (existing dependency resolution); disabling `index` disables `ai`.
- Disabled: no thread, no process, no file, frontend code not loaded (lazy import, like `index`).
- Settings texts in en and fr; each option shows its disk size under the checkbox (filled by ticket 03).
- Tests: module manifest and dependency resolution, settings defaults and validation.

## Answer

Done on 2026-12-03.

- `crates/fennec-ai` (`AiModule`, `AiOptions`, `options_from`), registered in the app after `index`. It holds nothing yet: no thread, process or file, and no frontend code to load.
- `SettingField` gained `hidden` (serialized only when true): `explanations` is stored and validated but not shown until 3b.
- `semantic_search` defaults to **on**: enabling the module is the single click that starts semantic search (ticket 03 downloads on module enable, not only on the option's checkbox).
- Ranges: `idle_unload_minutes` 0 to 1,440, `vram_margin_mb` 0 to 32,768.
- **Deviation**: turning `index` off while `ai` is on is **refused** with a message (existing `Required` rule), not cascaded to `ai`, because disabling `ai` deletes its models (ticket 03). A saved state with `index` off still loads with `ai` off. The settings dialog now explains both refusals in the UI language (`modules.needs`, `modules.required`) instead of the raw backend error.
- The disk size under each option is left to ticket 03.
