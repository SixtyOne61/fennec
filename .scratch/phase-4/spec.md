# Spec: Fennec Phase 4 (audit follow-ups)

Status: ready-for-agent

Phase 4 acts on the v0.8.0 audit of 2026-12-04 (`.scratch/audit/audit-2026-12-04.md`), accepted by the author the same day. No new big feature area: Fennec gets faster on large projects, kinder to the GPU the Unreal editor needs, diagnosable, and open to external agents without embedding any.

## Product principles (unchanged, restated)

- Fennec is a **light, Unreal-oriented code IDE without a debugger**: build / run / logs, read-only navigation, and a small **local** LLM that only explains code, files and errors and helps find features. Writing code stays in an external agent (Claude Code or another) or editor.
- **AI autonomy**: Fennec uses only its local model (or a local OpenAI-compatible server). It never embeds an external agent, never calls a cloud API, never shows an external agent's answers, and never depends on one to work.
- **Outward openings are allowed** and optional: a read-only MCP server so an external agent can read what Fennec knows (ticket 09), a hand-off button that launches the configured agent with a context file (ticket 11), `fennec <file>:<line>` (ticket 03).
- Memory targets do not move: idle RAM < 250 MB for the whole process tree with an Unreal project open and indexed; Fennec costs nothing more when a feature is not in use.

## Tickets

| # | Ticket | Blocked by |
| --- | --- | --- |
| 01 | File logger and panic hook | |
| 02 | Unload AI models on build and Play, own idle delay for the LLM | |
| 03 | Open a file at a line from the command line | |
| 04 | Index walk limited to code folders for Unreal projects | |
| 05 | Idle cost: blocking event bus, adaptive log tail and editor monitor, AI code split | |
| 06 | README and positioning, spec statuses | |
| 07 | Explain a selection and engine headers; default shortcut; copy answer | |
| 08 | Text search without a disk walk; semantic reopen by date and size | |
| 09 | Read-only MCP server (`fennec mcp`) | |
| 10 | Ask mode: a question answered from semantic search by the local LLM | 07 |
| 11 | Hand-off to an external agent, and copy context | 07 |
| 12 | Split `Session` and `commands.rs` by domain | 01-11 |
| 13 | IPC types generated from Rust | 12 |
| 14 | Measures and docs of Phase 4 (author's machine) | 01-13, 15 |
| 15 | "New" marker on console panes (asked 2026-12-04) | |

## Non-goals

- No in-app chat, no conversation history, no cloud AI, no external agent embedded (see principles).
- No `fennec://` URL scheme yet (ticket 03 does the command line only).
- No choice of a second, lighter LLM yet: ticket 14 benchmarks candidates first.
- No persisted file inventory on disk (ticket 08 keeps it in memory).

## Definition of done for every ticket

- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and in `app/`: `npm run check`, `npm test`, `npm run build` all pass.
- New behaviour has tests (Rust unit or integration tests, vitest for pure frontend logic).
- UI text exists in `app/src/locales/en.ts` and `fr.ts`.
- `docs/architecture.md` (and an ADR when a decision is new and lasting) is updated when the ticket changes how something works.
- The ticket file gets `Status: done` and an `## Answer` section (what was done, what was left), like phase 3 tickets.
