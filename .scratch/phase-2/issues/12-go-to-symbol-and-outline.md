# Go to symbol in project, file outline

Status: done
Type: task
Blocked by: 09

Spec: "Features and keybindings" (4, 5).

## Acceptance

- Ctrl+T (`go_to_symbol`): quick picker over every project symbol (and engine symbols when that option is on), fuzzy matched in Rust on the name; kind, container and file shown; max 50 results; the matching state is freed on close.
- Ctrl+Shift+O (`file_outline`): the symbols of the active file in file order, indented by container, filtered as you type.
- Both jump to the line and push the history.
- Work while indexing (partial results) and say so when the index is not complete.
- Tests: symbol query ranking, outline order and nesting.
