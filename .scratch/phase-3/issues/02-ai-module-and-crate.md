# Module `ai` and crate `fennec-ai`

Status: ready-for-agent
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
