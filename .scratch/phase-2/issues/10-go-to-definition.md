# Go to definition and include resolution

Status: done
Type: task
Blocked by: 09

Spec: "Include resolution", "Features and keybindings" (1).

## Acceptance

- Include resolution: `#include "A/B.h"` matched by path suffix against indexed files; ties broken by same folder > same module > project > engine. No UBT include paths.
- Definition lookup for an identifier, with the qualifier before the cursor (`Foo::`) and the current file, ranked: qualified context > same file > files included by the current file (transitively, bounded depth) > project > engine; definitions before declarations.
- Jumps straight to the target when one candidate clearly wins, otherwise shows a candidate list (QuickPicker) with file, line and kind.
- F12 (`go_to_definition`, configurable) and Ctrl+click in the viewer on the identifier under the cursor. Ctrl+click on an `#include` line opens the file.
- Pushes the position in the Back/Forward history before jumping.
- Nothing found: a short notice, never an error dialog.
- Tests: ranking rules (qualifier, same file, included, project, declaration vs definition), include suffix resolution and tie-breaks. Manual check on SpaceL.
