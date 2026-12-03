# AI side panel

Status: needs-triage
Type: task
Blocked by: 10

Spec: "Interface" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- A collapsible panel on the right of the viewer, width remembered per project. Hidden when the module or the option is off.
- Shows what is being explained (symbol, file or error) and streams the answer as markdown (code blocks highlighted like the viewer). `file:line` references are links that open the viewer.
- Stop button during generation. A new request replaces the current answer. No history, nothing kept when the project closes.
- States: model loading, generating, stopped, error with its reason.
- Texts in en and fr. Frontend tests for the states and the link parsing.
