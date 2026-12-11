# One overlay stack: exclusive modals, Escape closes the top one, shortcuts held under a modal

Status: done
Type: task

Audit A1 and A2 (`.scratch/audit/audit-ux-2026-12-11.md`).

## Problem

- `App.svelte:onKey` runs every bound action whatever is open; only the shortcut capture in Settings is protected (`data-capture-keys`).
  - Ctrl+P or Ctrl+Shift+P inside Settings opens Go to file / the palette **under** Settings: both use `.modal-backdrop` (`z-index: 50`, `app.css`) and `QuickOpen` / `Palette` come before `SettingsDialog` in `App.svelte`'s markup. The hidden input takes the focus, and the first Escape closes the hidden modal.
  - F5, Ctrl+Shift+B, Ctrl+W, Ctrl+B act behind an open modal.
  - Ctrl+P inside the palette shows both modals at once.
- Escape has several uncoordinated `window` listeners: `SelectionPicker.svelte` and `ToastHistory.svelte` listen on `window` like `App.svelte`; `stopPropagation()` does not stop other listeners on the same target, so one Escape closes the popover **and** the next modal of `App`'s chain.
- `CleanDialog` (module `unreal`) cannot be closed with Escape (not in `App`'s chain, no listener of its own).
- The toolbar menus (Build ▾, Play ▾, Debug ▾ in `Toolbar.svelte`, ⋯ in `modules/unreal/UnrealMenu.svelte`) close only on a click, never with Escape.

## Acceptance

- **Exclusive modals.** The booleans and nullable objects `paletteOpen`, `quickOpen`, `symbolSearch`, `outlineOpen`, `settingsOpen`, `cleanOpen`, `attachPicker`, `picker`, `definitionPicker`, `locationPicker` become one state (e.g. `app.modal: { kind: "palette" } | { kind: "definitionPicker", name, candidates } | … | null`) or are kept behind helpers that guarantee **at most one modal is open**. Opening a modal closes the one before it (Settings → Ctrl+P shows Go to file alone, on top, focused). Every place that reads or sets them is updated (`App.svelte`, `actions.svelte.ts`, `FileViewer.svelte`'s `modalOpen`, `codeNav.ts`, `state.svelte.ts` `resetProject`, notices that open the attach picker, the debug module…).
- **One Escape handler.** A small overlay stack (pure module, e.g. `lib/overlays.ts`, with tests) holds modals **and** popovers/menus (selection popover, toast history, toolbar menus, Unreal menu, context menu). Escape closes only the topmost overlay. `SelectionPicker` and `ToastHistory` drop their own `window` Escape listeners and register in the stack instead. The context menu may keep its own key handling as long as an Escape there does not also close something else.
- `CleanDialog` closes with Escape (unless a clean is running: then Escape does nothing).
- The toolbar menus and the Unreal menu close with Escape; opening one closes the others (it is already the case between Build/Play/Debug through the window click; keep it).
- **Shortcuts under a modal.** While a modal is open, the global shortcuts do not run, except: Escape, and the shortcut that opened the current modal when it is meant to toggle it (pressing Ctrl+Shift+P in the palette closes it). Shortcuts that open another modal (Ctrl+P, Ctrl+T, Ctrl+Shift+O, Ctrl+,, Ctrl+Shift+P) replace the current modal. Shortcuts that act on the workspace (play, build, stop, close tab, toggle sidebar, debug steps…) are ignored while a modal is open. Write the rule as a pure function (`keys.ts` or `overlays.ts`) with tests.
- Popovers and menus (not modals) do not block shortcuts, but an action that runs closes them.
- Ctrl+F handling in `App.svelte` (viewer find bar) does nothing while a modal is open.
- Tests (vitest): the stack (push, pop on Escape, a modal replacing another, a menu over nothing), the shortcut filter under each kind of overlay.
- Frontend only.

## Notes

- Keep the lazy loading: `AttachPicker` and `CleanDialog` are imported only while open.
- `FileViewer.svelte` closes the find bar when a modal opens (`modalOpen`); it should read the new state.
- Check by hand afterwards: Settings → Ctrl+P; palette → Ctrl+P; selection popover → Escape (only it closes); Clean dialog → Escape; F5 inside Settings does nothing.

## Comments

**Done (2026-12-11).**

- `app/src/lib/overlays.ts` (+ `overlays.test.ts`): `OverlayStack` (push / remove / escape / closePopovers; a modal pushed closes the popovers, an overlay may refuse to close) and `shortcutUnderModal(action, modal)` → `run` | `close` | `ignore`.
- `state.svelte.ts`: the ten flags become `app.modal: Modal | null` with `openModal` / `closeModal(kind?)` / `modalKind()`. A Deep Clean that runs (`busy`) cannot be closed or replaced. `resetProject` closes the project's modals (Settings and the palette stay).
- `App.svelte`: the open modal is pushed on the stack by an `$effect`; Escape → `overlays.escape()` only; bound shortcuts (and the mouse back/forward buttons) go through `shortcutUnderModal` and close the popovers when they run; Ctrl+F does nothing under a modal.
- Popovers in the stack: build selection, toast history, Build/Play/Debug menus, Unreal ⋯ menu, context menu (it keeps its own Escape, which stops there). `SelectionPicker` and `ToastHistory` have no `window` Escape listener any more.
- `CleanDialog`: Escape and backdrop close it unless a clean runs; Cancel is disabled while it runs.
- Toggles: the palette, Go to file, Go to symbol, Outline and Settings shortcuts close their own modal; Attach and Deep Clean only open.

To check by hand: Settings → Ctrl+P (Go to file alone, focused); palette → Ctrl+P; palette → Ctrl+Shift+P (closes); selection popover → Escape (only it closes); toast history → Escape; Build ▾ / ⋯ → Escape; Clean dialog → Escape (and during a clean: nothing); F5 / Ctrl+W / Ctrl+B inside Settings do nothing; right-click menu → Escape closes only the menu.
