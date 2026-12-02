# Text search (Search view)

Status: ready-for-agent
Type: task
Blocked by: 01, 02

Spec: "Text search", "Memory use". Decided 2026-12-01/02.

## Acceptance

- Ctrl+Shift+F (configurable `find_in_files`) shows the sidebar on the Search view and focuses the query.
- Options: regex, match case, whole word, include globs, exclude globs.
- Search as you type (300 ms debounce); a new query cancels the running one; results streamed over the existing event bus, grouped by file, with line and match highlight.
- Walks the disk each time (parallel `ignore` walker, same exclusions as ticket 01); nothing kept between searches.
- Cap 10,000 matches, with a visible "limit reached" message. Binary files and files > 2 MB skipped. OneDrive placeholders not read.
- Click on a match opens the file at the line in the viewer.
- No "Include engine" checkbox yet (2b).
- Tests: matcher options (regex / case / whole word), cap, binary and size skipping, cancellation.
- Manual check on Powerz: time to first results.
