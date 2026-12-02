// Text search results as flat rows for a virtualized list: one row per file
// (collapsible) followed by one row per matching line. Plain TypeScript, no
// Svelte: up to 10,000 matches must not become deep reactive proxies.
import type { FileMatches, LineMatch } from "./ipc";

/** Matches one search reports at most (`MAX_MATCHES` in `fennec-files`). */
export const MAX_RESULTS = 10_000;

export type ResultRow =
  | { kind: "file"; path: string; matches: number; collapsed: boolean }
  | { kind: "line"; path: string; match: LineMatch };

export class SearchResults {
  private files: FileMatches[] = [];
  private counts = new Map<string, number>();
  private collapsed = new Set<string>();
  private flat: ResultRow[] = [];
  /** Matches received so far. */
  matches = 0;

  get fileCount(): number {
    return this.files.length;
  }

  clear() {
    this.files = [];
    this.counts.clear();
    this.collapsed.clear();
    this.flat = [];
    this.matches = 0;
  }

  /** Appends files as they arrive (rows are appended, not rebuilt). */
  add(files: FileMatches[]) {
    for (const f of files) {
      const n = f.lines.reduce((sum, l) => sum + l.matches, 0);
      this.files.push(f);
      this.counts.set(f.path, n);
      this.matches += n;
      this.pushRows(f);
    }
  }

  private pushRows(f: FileMatches) {
    const collapsed = this.collapsed.has(f.path);
    this.flat.push({ kind: "file", path: f.path, matches: this.counts.get(f.path) ?? 0, collapsed });
    if (!collapsed) for (const match of f.lines) this.flat.push({ kind: "line", path: f.path, match });
  }

  private rebuild() {
    this.flat = [];
    for (const f of this.files) this.pushRows(f);
  }

  toggle(path: string) {
    if (!this.collapsed.delete(path)) this.collapsed.add(path);
    this.rebuild();
  }

  /** Collapses every file, or expands them all when all are collapsed. */
  toggleAll() {
    if (this.allCollapsed()) this.collapsed.clear();
    else for (const f of this.files) this.collapsed.add(f.path);
    this.rebuild();
  }

  allCollapsed(): boolean {
    return this.files.length > 0 && this.files.every((f) => this.collapsed.has(f.path));
  }

  /** The rows to show; the same array until the next change. */
  rows(): readonly ResultRow[] {
    return this.flat;
  }
}

/** `text` cut into plain and highlighted parts; ranges are JS string indices, in order. */
export function segments(text: string, ranges: readonly [number, number][]): { text: string; hit: boolean }[] {
  const out: { text: string; hit: boolean }[] = [];
  let at = 0;
  for (const [a, b] of ranges) {
    const start = Math.max(at, Math.min(a, text.length));
    const end = Math.min(b, text.length);
    if (end <= start) continue;
    if (start > at) out.push({ text: text.slice(at, start), hit: false });
    out.push({ text: text.slice(start, end), hit: true });
    at = end;
  }
  if (at < text.length) out.push({ text: text.slice(at), hit: false });
  return out;
}

/** File name and parent folder of a relative `/`-separated path. */
export function splitPath(path: string): { name: string; dir: string } {
  const i = path.lastIndexOf("/");
  return i < 0 ? { name: path, dir: "" } : { name: path.slice(i + 1), dir: path.slice(0, i) };
}
