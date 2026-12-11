# Palette shows disabled commands with a reason, recent commands; shortcut conflicts, unbind, reset

Status: ready-for-agent
Type: task
Blocked by: 02

Audit section B, Palette and shortcuts (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- The palette (`components/Palette.svelte`) hides disabled commands: "Debug", "Explain…", "Live Coding"… cannot be discovered, nor why they are missing.
- No recent commands when the query is empty.
- Shortcut settings (`components/SettingsDialog.svelte`, keybindings section):
  - no conflict detection: binding Ctrl+P to Build leaves Go to file on the same key, and the first action in the object's order wins silently (`actionsFor` / `pickAction` in `lib/keys.ts`);
  - no way to unbind (Escape only cancels the capture);
  - no reset (one or all);
  - no search; debug actions are listed even with the module off.

## Acceptance

- **Palette**: disabled commands are listed after the enabled ones that match, greyed, with the reason from ticket 02 on the row; picking one does nothing (or shows the reason, no toast). Enabled commands rank first.
- **Recent**: the last 5 commands run from the palette or a shortcut (memory, per window; persisted only if trivial through existing settings, otherwise memory only) show first when the query is empty.
- **Conflicts**: capturing a combo already bound to another action shows, inline in the row, "Also bound to X" with "Replace" (unbinds the other) and "Keep both" for the legitimate pairs of `DEBUG_SESSION_KEYS` (F5 Play / Continue, which `pickAction` resolves by phase): a conflict between a debug-session key and a non-session key is **not** reported. Write the conflict rule in `lib/keys.ts`, tested.
- **Unbind**: while capturing, Backspace / Delete unbinds (saved as `""`, which `actionsFor` already ignores). Escape still cancels.
- **Reset**: a reset button per row when it differs from the default, and "Reset all". Defaults come from the backend (`fennec-settings` `default_keybindings`); expose them in `bootstrap` or a new command, with the generated IPC types.
- **Filter**: a search field above the table (action label or combo). Actions of a disabled module are hidden (or grouped under the module, collapsed).
- Tests (vitest): palette ordering with disabled commands, recent list, conflict rule (including the F5 pair), unbind.
- Locales en / fr.
