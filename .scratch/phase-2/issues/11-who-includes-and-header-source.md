# Who includes this file, header/source toggle

Status: done
Type: task
Blocked by: 10

Spec: "Features and keybindings" (2, 3).

## Acceptance

- "Who includes this file" (`who_includes`, command palette): lists the files whose `#include` resolves to the active file, in a QuickPicker, jumping to the include line.
- Header/source toggle (Alt+O, `toggle_header_source`): from `Foo.h` to `Foo.cpp` and back, same base name, looking in the same folder, the matching `Public`/`Private` or `Classes`/`Private` folder, then anywhere in the project. Several candidates: list.
- Header/source falls back to the file list when the index is off or not ready.
- Tests: toggle across Public/Private and Classes/Private layouts, `.inl`; who-includes with suffix ties.
