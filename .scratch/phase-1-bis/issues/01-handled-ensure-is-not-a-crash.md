# Handled ensures are reported as crashes

Status: ready-for-agent
Type: task

## Problem

`crates/fennec-diagnostics/src/unreal_log.rs` gives `Severity::Crash` to every `=== Handled ensure: ===` block and to `Ensure condition failed:` lines. A handled ensure does not stop the editor. Consequences:

- each distinct ensure raises a **sticky** crash toast (`state.svelte.ts`, `onAlert`) and a Critical taskbar flash;
- the status bar turns crash-colored (`StatusBar.svelte`, `.alarm` as soon as one crash problem exists) and stays so for the whole session;
- real crashes (Critical error, Fatal, editor gone) are drowned among ensures.

## Proposal

- Handled ensure -> `Severity::Error` (still folded with its call stack, still in Problems).
- Keep `Crash` for `=== Critical error: ===`, `Fatal`, `Assertion failed:`, `Unhandled Exception:` and unexpected editor exit.
- Update the parser tests and fixture expectations.

## Decision needed

The spec groups "Crash/Assert" at the top level but does not name ensures. Confirm ensures go to Error (recommended) or get a dedicated level.

## Decision (2026-12-02)

Ensures go to `Severity::Error`, no dedicated level. Keep the `Ensure` category on the Problem so they can be filtered.
