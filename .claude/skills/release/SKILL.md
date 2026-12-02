---
name: release
description: Publishes a new version of Fennec (release notes since the last tag, version number, tag, GitHub release). Use when the user asks for a release or a new version, or accepts a proposed release.
---

# Publish a version

Each step ends on its criterion; move to the next one only once it is met.

## 1. Inventory since the last version

```powershell
git describe --tags --abbrev=0          # last tag, e.g. v0.1.0
git log <tag>..HEAD --format='--- %h %s%n%b'
```

Read every commit; when the message does not say what the user will see, read its diff (`git show <hash> --stat`, then the useful files). `chore(release)` commits and pure maintenance (`test`, `refactor`, `ci`, `docs`, `chore`) do not go in the notes.

Done when: every commit since the tag is classified "visible" (with what the user notices) or "internal". If the working tree has uncommitted changes, first ask what to do with them.

## 2. Version number

The one the user gives, otherwise (SemVer, pre-1.0): a `feat` → minor (`0.1.0` → `0.2.0`), only `fix`/`perf` → patch (`0.1.0` → `0.1.1`). Propose it if it was not given.

## 3. Release notes

Write `docs/releases/v<version>.md`. The workflow reads it: it becomes the release text **and** the `notes` field of `latest.json`, shown in the app's native "update available" dialog as **plain text**. So:

- one opening sentence, then groups: a title alone on its line (`Toolbar`, `Problems`, `Unreal`...), then `- ` bullets;
- no `**`, `#`, links or code: nothing that would show as raw symbols;
- in English, from the user's point of view (what they see or can do), one idea per bullet, no file names or implementation details;
- short: about ten bullets at most, major changes first.

Model: earlier notes in `docs/releases/`, and `CHANGELOG.md` for 0.1.0.

Done when: every "visible" commit is covered by a bullet, and no bullet describes an "internal" commit.

## 4. Version commit

The version lives in `Cargo.toml` under `[workspace.package]` (single source; `tauri.conf.json` has none) and in `app/package.json`:

```powershell
# edit `version = "..."` under [workspace.package] in Cargo.toml, then:
cargo check -p fennec-app                         # updates Cargo.lock
cd app; npm version <version> --no-git-tag-version; npm ci; cd ..
```

Commit these files and the notes, message `chore(release): v<version>` (plus the usual Co-Authored-By line).

Done when: `npm ci` succeeds in `app/`, `git status` is clean and `git diff HEAD~1 --stat` shows exactly `Cargo.toml`, `Cargo.lock`, `app/package.json`, `app/package-lock.json` and `docs/releases/v<version>.md`.

## 5. Tag and workflow

```powershell
git push origin main
git tag v<version>; git push origin v<version>
gh run list --workflow release.yml --limit 1      # get the run id
gh run watch <id> --exit-status                   # ~10 min, run it in the background
```

The workflow checks that the tag equals the `Cargo.toml` version and that the notes file exists, builds, signs, measures startup and memory, and creates a **draft** release.

Done when: the run is green and `gh release view v<version> --json isDraft,assets` shows a draft with `latest.json`, the `-setup.exe` installer and its `.sig`, and `SHA256SUMS.txt`. Check that the notes arrived: `gh release download v<version> -p latest.json -O -` must contain them in `notes`.

If the run fails: read the log (`gh run view <id> --log-failed`), fix, delete the tag (`git push origin :refs/tags/v<version>; git tag -d v<version>`) and any draft release, then redo the step.

## 6. Publication

Publishing makes the update visible to every user: show the notes to the user and wait for their explicit agreement, then:

```powershell
gh release edit v<version> --draft=false --latest
```

Done when: `gh release view v<version> --json isDraft` returns `false`, or the user chose to keep the draft (then give them the release link).
