# AI side panel

Status: done
Type: task
Blocked by: none (10 done)

Spec: "Interface" (3b). Written ahead; reviewed when 3a ships.

## Acceptance

- A collapsible panel on the right of the viewer, width remembered per project. Hidden when the module or the option is off.
- Shows what is being explained (symbol, file or error) and streams the answer as markdown (code blocks highlighted like the viewer). `file:line` references are links that open the viewer.
- Stop button during generation. A new request replaces the current answer. No history, nothing kept when the project closes.
- States: model loading, generating, stopped, error with its reason.
- Texts in en and fr. Frontend tests for the states and the link parsing.

## Answer

Done on 2026-12-04.

- **Panel** (`AiPanel.svelte`): a column on the right of the whole workspace (viewer and bottom panel), with a divider to resize it. Header with the Stop button (while a request is in flight) and a close button; below, a badge for what is explained (Symbol, File, Error) and its title, then the answer, then a line saying it comes from a local model and can be wrong. It is drawn only while the `ai` module and its Explanations option are on (`explanationsOn()`), and loaded with `import()` the first time.
- **Layout per project**: `aiPanelOpen` (closed by default) and `aiPanelWidth` (380 px, kept between 260 and 800) are saved with the other layout fields (`Layout` in `fennec-settings`, `layout.ts`); old state files load as closed.
- **States** (`lib/explain.ts`, pure): `idle`, `starting` (context, model load; "Loading the AI model…" while the LLM process loads, "Preparing the question…" before), `generating`, `done`, `stopped`, `error` with its code and reason. Stop shows at once and the tokens still on their way are dropped; the text already received stays after a stop or an error. A new request replaces the answer, and events of an older request id are ignored.
- **Store** (`lib/explain.svelte.ts`): `explainTarget(target)` (opens the panel and sends `explain`; this is what ticket 12 calls), `stopExplanation()`, `resetExplanation()` (called when the project closes or another opens: nothing is kept). The language is the UI's.
- **Markdown** (`lib/markdown.ts`, `Markdown.svelte`): a small reader that builds a tree drawn by Svelte, never HTML, so what the model writes cannot inject markup (also tested for `<img onerror>`, `<script>`, inside code and code blocks). Headings, paragraphs, nested lists, quotes, code blocks (an unclosed one while streaming too), `code`, strong, emphasis, tables as plain text, links reduced to their text. Identifiers such as `_SpawningNPCId` are left alone.
- **Code blocks** use the viewer's parsers (C++, C#) and its colors (`--cm-*` tokens) through `lib/codeHighlight.ts`.
- **`file:line` references** (`Source/Foo.cpp:42`, `Foo.h:7-19`, `C:\Game\Foo.cpp:3`, in text or in backticks) are buttons that open the viewer at that line. `std::vector`, `Foo.cpp`, `Foo.cpp:abc` and the like are not references.
- **Status bar**: the explanation model has its own runtime slot (`app.llmRuntime`); the bar shows it when it is loading, in memory or failed, else the embedding model as before. "Unload the AI model" stops both.
- **Texts** in en and fr (`explain.*`). New `sparkles` icon.
- **Tests** (all pass, `svelte-check` clean): 11 for the states, 15 for the Markdown reader and the location parser, 6 server-side renders of the component (escaping, location buttons, colored code, lists), layout round trips, and the Rust layout round trip.

### Not done here

- Nothing opens the panel yet apart from `explainTarget`: the menu entries, the ✨ buttons and the palette commands are ticket 12. The "Download the explanation model" button for `explanationsOff` is ticket 12 too (the panel shows the message for now).
- The panel was checked through tests and server-side renders, not seen in the running app.

## Comments

2026-12-04, triage: no change needed. Ready once 10 is resolved. Reuse the viewer's highlighting and the existing `file:line` opening, as the Problems view does.
