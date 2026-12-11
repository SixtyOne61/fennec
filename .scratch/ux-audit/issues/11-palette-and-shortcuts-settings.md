# Palette shows disabled commands with a reason, recent commands; shortcut conflicts, unbind, reset

Status: done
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

## Answer

- **Palette** (`components/Palette.svelte`, pure ordering in `lib/palette.ts` `paletteItems`): disabled commands are listed after the enabled ones that match, greyed, with their reason on the row; Enter or a click on one does nothing (`QuickPicker` takes a `disabled` predicate, `aria-disabled`). Reasons: the `RULES` of ticket 02, and for the other guarded commands a `why` key in the registry (`reason.noFolder`, `noFile`, `oneTab`, `noIndex`, `noDebugSession`, else `reason.unavailable`); `commands()` gives every guarded command a `reason`, so `disabledReason` / toolbar tooltips gain them too.
- **Recent**: `app.recentCommands` (memory, per window, not saved), the last 5 commands run from the palette or a keyboard shortcut (`pushRecent`; `runCommand` now says whether it ran; the mouse back / forward buttons and the palette itself are not recorded). Shown first, tagged "Recent", when the query is empty.
- **Conflicts** (`lib/keys.ts` `bindingConflicts`): another action on the same combo is reported, except a debug-session key with a non-session key (F5 Play / Continue) or two session keys of different phases, which `pickAction` resolves. In Settings, each conflicting row shows "Also bound to X" with "Replace" (unbinds the others) and "Keep both" (hides the notice for that pair and combo while the dialog is open).
- **Unbind**: while capturing, Backspace / Delete without modifier saves `""` (`captureKey`); Escape cancels; Ctrl+Delete etc. still bind.
- **Reset**: "Reset" per row when it differs from its default (`differsFromDefault`, combos normalized), "Reset all" above the table. Defaults come from the backend: `Bootstrap.defaultKeybindings` (`fennec_settings::default_keybindings()`), bindings regenerated → `app.defaultKeybindings`.
- **Filter**: a search field above the table (label or combo, case ignored); rows sorted by label; actions of a module that is off (`debug`: debug / attach / session keys / breakpoints / panel; `ai`: explain_* / ask_project) are hidden (`visibleBindings`, `actionModule`).
- Tests: `lib/palette.test.ts` (ordering with disabled commands, recent list), `lib/keybindingSettings.test.ts` (conflict rule including F5, capture / unbind, filter, module hiding, reset diff). Locales en / fr.
- `npm test`, `npm run check`, `npm run build`, `cargo test -p fennec-app`, `cargo clippy -p fennec-app --all-targets` pass.

**To check by hand**: palette with no project: "Build", "Debug", "Close project"… listed greyed with their reason, Enter on them does nothing; run two commands then reopen the palette: they come first, tagged "Recent"; Settings > Shortcuts: bind Build to Ctrl+P → "Also bound to Go to file" on both rows, "Replace" leaves Go to file unbound, "Keep both" hides the notice; Backspace while capturing shows "None"; "Reset" / "Reset all" restore the defaults and survive a restart; search "f5" filters; with the Debug module off, no debug action listed; F5 Play / Continue shows no conflict.
