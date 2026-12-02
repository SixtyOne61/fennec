# Contributing to Fennec

Thanks for your interest! Fennec aims to stay small and fast, so every change is weighed against its cost in memory, startup time and complexity.

## Before you start

- For anything bigger than a bug fix, open an issue first so we can agree on the approach.
- Read [docs/architecture.md](docs/architecture.md) and the decision records in [docs/adr](docs/adr). If your change contradicts an ADR, say so in the PR and explain why.
- Domain terms are defined in `GLOSSARY.md` once it exists; please use them.

## Setup

Requirements: Rust stable, Node.js 20+, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
cd app && npm ci
npm run tauri dev
```

## Checks (CI runs the same)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && npm run check && npm test && npm run build
```

## Guidelines

- **Rust**: one crate per responsibility (`crates/fennec-*`). Keep Tauri out of the crates so they test with plain `cargo test`. Providers describe processes with `CommandSpec`; they never spawn them.
- **New project types** (CMake, Cargo, npm...): add a module that implements `ProjectProvider` (see `crates/fennec-dotnet` for a small example).
- **Parsers**: every new compiler or log format comes with tests, ideally on a real captured output in `tests/fixtures/` (remove usernames and machine names).
- **Frontend**: Svelte 5 runes, no UI framework, colors only through the CSS tokens in `app.css`. Heavy code (like CodeMirror) is loaded with `import()` only when needed.
- **Strings**: every UI string goes in `app/src/locales/en.ts` and `fr.ts` (a test checks both have the same keys).
- **Performance**: if your change may affect memory or startup, run `scripts/measure-perf.ps1` before and after and put the numbers in the PR.

## Commits and releases

Commits and PR titles follow [Conventional Commits](https://www.conventionalcommits.org): `feat(unreal): ...`, `fix(diagnostics): ...`, `docs: ...`, `chore(ci): ...`. Scopes are the crate or area names (`core`, `diagnostics`, `runner`, `settings`, `unreal`, `dotnet`, `app`, `ci`).

### Publishing a version

The Claude Code skill `/release` (`.claude/skills/release/`) does all of these steps, notes included.

1. Set the version (SemVer) in `Cargo.toml` under `[workspace.package]`: it is the only source, `tauri.conf.json` has none. Set `app/package.json` to the same value for consistency (`npm version <version> --no-git-tag-version` in `app/`), then `cargo check` to update `Cargo.lock`.
2. Write the release notes in `docs/releases/vX.Y.Z.md`. They become the release text and are shown, as plain text, in the app's "update available" dialog: no Markdown (`**`, `#`, links), only group titles on their own line and `- ` bullets.
3. Commit (`chore(release): vX.Y.Z`), push, then create and push the matching tag:

   ```powershell
   git tag v0.2.0; git push origin v0.2.0
   ```

4. `.github/workflows/release.yml` checks that the tag matches `Cargo.toml`, builds and signs the installer and creates a **draft** release with the notes, `latest.json` and `SHA256SUMS.txt`. Review it, then publish it: users see the update at their next check.

## License

By contributing, you agree that your contributions are dual licensed under MIT OR Apache-2.0, as described in the README.
