# Problems panel: click, keyboard, filter, grouping

Status: ready-for-agent
Type: task

From 03. Decided 2026-12-02.

## Acceptance

- Single click selects the row and opens the viewer. Details (call stack, occurrences) toggle with a chevron or `→`/`←`, never on double click.
- Keyboard: `↑`/`↓` move the selection and update the viewer, `Enter` focuses the viewer, `→`/`←` expand/collapse.
- New configurable actions in `fennec-settings` defaults: `next_problem = "F8"`, `previous_problem = "Shift+F8"`, working from anywhere in the workspace. Panel keys stay fixed.
- Text filter on message, file and category.
- "Group by file" toggle, off by default, persisted per project (ticket 08).
- Labels in `en` and `fr` locales; tests for the filter and grouping helpers.
