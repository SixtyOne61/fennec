# README and positioning, spec statuses

Status: done
Type: task

Audit §1. The README still says "A tiny launcher", has a "Features (v0.1)" heading that lists v0.8 features, says "Not in v0.1: ... no file index or AI", and its performance table stops at 0.1.0.

## Acceptance

- README tagline and intro present Fennec as a light, Unreal-oriented code IDE without a debugger, companion to the agent you code with: three pillars, build/run/logs, navigation (C++/C# symbol index), local explanations and semantic search; .NET support stays mentioned. State the AI principle in one or two sentences: local model only, nothing leaves the machine, no agent embedded.
- "Features" heading without a version; the list stays accurate to v0.8.0 (keep the existing bullet content, reorganised under the three pillars). Remove the obsolete "Not in v0.1" paragraph; replace it with a short "What Fennec is not" (no debugger, no code editing, no cloud AI, no built-in coding agent).
- Performance table: rows from `docs/performance.md` (0.1.0, and the latest whole-app readings: 105.2 MB with AI on and Powerz indexed and prepared, 88.8 MB not prepared, startup ~0.26 s), with a link to the full history.
- Roadmap: phases 2 and 3 marked done (v0.4 to v0.8); Phase 4 summarised from `.scratch/phase-4/spec.md` in a few bullets.
- `app/src-tauri/tauri.conf.json` `shortDescription` and `app/src-tauri/Cargo.toml` `description` follow the new positioning (no "launcher").
- `.scratch/mvp/spec.md`, `.scratch/phase-1-bis/spec.md`, `.scratch/phase-2/spec.md`, `.scratch/phase-3/spec.md`: `Status: done`. Issue files that are `ready-for-human` in phases 2 and 3 are left as they are.
- English, same tone as the current README: short sentences, no marketing superlatives.

## Answer

- `README.md` rewritten: tagline and intro as a light, Unreal-oriented IDE without a debugger, with the AI principle in one paragraph (local model only, nothing leaves the machine, no coding agent embedded). Install, Build from source, Contributing and License kept.
- Features grouped under three pillars (build/run/logs, navigation, local AI) plus "Other"; the existing bullets kept. Navigation (file tree, Ctrl+P, text search, C++/C# symbol index, viewer) added, since it shipped in v0.4 to v0.6 and was missing.
- "Not in v0.1" replaced by "What Fennec is not". Performance table now lists 0.1.0 and the two 2026-12-04 whole-app readings from `docs/performance.md`, with a link to the full history.
- Roadmap: phases 2 and 3 marked done (v0.4 to v0.8); Phase 4 summarised as planned, not shipped.
- `shortDescription` (tauri.conf.json) and `description` (Cargo.toml) no longer say "launcher".
- `Status: done` in the four phase specs (mvp, phase-1-bis, phase-2, phase-3). Issue files left as they were.
- Not done, for the author: the Install section still has the v0.1 code-signing note, which I could not verify against the current release, so it was kept as is.
