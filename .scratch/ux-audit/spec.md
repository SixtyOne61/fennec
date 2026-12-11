# Spec: UX audit follow-ups (v0.10)

Status: ready-for-agent

This acts on the UX audit of 2026-12-11 (`.scratch/audit/audit-ux-2026-12-11.md`, written in French; the section ids A1-A15 and B below refer to it). The audit found behaviours that contradict each other (overlays stacked on one another, rules applied in one place and not in another, one action behaving differently depending on where it is triggered from) and smaller UX gaps.

Most contradictions come from three missing cross-cutting mechanisms:

1. **One overlay stack** (modals, popovers, menus) that decides who gets Escape and the keyboard shortcuts.
2. **One source of truth for "this action is possible now"**, shared by the toolbar, menus, shortcuts and the palette.
3. **One rule for feedback** (copy, errors, destructive actions): when a toast shows, when a confirmation is asked, in which language.

## Principles

- Frontend first (`app/src`); the backend changes only where a ticket says so.
- Nothing new is loaded at startup: modules stay lazy (ADR-0002), and no ticket adds idle cost.
- Every user-visible string goes through `t()` with an entry in both `locales/en.ts` and `locales/fr.ts`.
- Pure logic goes into `app/src/lib/*.ts` with vitest tests, like the existing code (`tabs.ts`, `toasts.ts`, `layout.ts`).
- `npm test`, `npm run check` and `npm run build` pass (in `app/`); Rust changes keep `cargo test` and `cargo clippy` green.
- No visual check is possible for an AFK agent: each ticket says, in its answer, what should be checked by hand in the running app.

## Tickets

| # | Ticket | Audit | Blocked by |
| --- | --- | --- | --- |
| 01 | One overlay stack: exclusive modals, Escape closes the top one, shortcuts held under a modal | A1, A2 | |
| 02 | One `enabled()` for toolbar, menus, shortcuts and palette; translated backend errors | A3, A12 | |
| 03 | Debug stops respect the user's tab and the closed Debug panel | A4 | |
| 04 | Explicit Problems filters (status bar counters, crash segment, reveal) | A5 | |
| 05 | Shared width budget for the side columns; resilient dividers | A6 | |
| 06 | Toasts: pause on hover, no overlap with bottom-right controls and history | A8 | 01 |
| 07 | Console click vs selection, one copy feedback, consistent Clear | A7, A10, A11 | |
| 08 | Close project: distinct control and confirmation while something runs | A9 | 01 |
| 09 | Viewer: Fennec's own context menu always; dropped source files open in the viewer; live position in the header | A13, A14, A15 | |
| 10 | Console: long lines readable, actions on hover, Crash chip | B (Console) | 07 |
| 11 | Palette shows disabled commands with a reason, recent commands; shortcut conflicts, unbind, reset | B (Palette, shortcuts) | 02 |
| 12 | Status bar priorities, collapsible bottom panel, AI panel command, Problems kept mounted | B (Layout, Status bar) | 02, 05 |

Tickets without a blocker can run in parallel, but 01, 02 and 07 touch shared files (`App.svelte`, `lib/actions.svelte.ts`, `lib/state.svelte.ts`): run them one after the other, or rebase carefully.
