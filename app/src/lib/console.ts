import type { Line } from "./ipc";

/** Lines kept per pane. Older lines are dropped in chunks. */
export const MAX_LINES = 50_000;
const DROP_CHUNK = 5_000;

/**
 * Append-only line store for one console pane. Not reactive on purpose: a
 * build can push thousands of lines per batch, so consumers watch `version`
 * instead of a deep-proxied array.
 */
export class LineBuffer {
  lines: Line[] = [];
  /** Bumped on every change. */
  version = 0;
  /** Bumped when lines are removed (clear or trim): indexes are invalid. */
  generation = 0;

  push(lines: Line[]) {
    for (const l of lines) this.lines.push(l);
    if (this.lines.length > MAX_LINES) {
      this.lines.splice(0, this.lines.length - MAX_LINES + DROP_CHUNK);
      this.generation++;
    }
    this.version++;
  }

  clear() {
    this.lines = [];
    this.generation++;
    this.version++;
  }
}

export interface LineFilter {
  text: string;
  /** Hidden levels (v, l, d, w, e, f). */
  hiddenLevels: Set<string>;
  /** Hidden Unreal categories. */
  mutedCategories: Set<string>;
}

export function matches(line: Line, f: LineFilter): boolean {
  if (f.hiddenLevels.has(line.l)) return false;
  if (line.c && f.mutedCategories.has(line.c)) return false;
  if (f.text && !line.t.toLowerCase().includes(f.text.toLowerCase())) return false;
  return true;
}

/**
 * Indexes of visible lines, updated incrementally while lines are only
 * appended, rebuilt when the filter or the buffer generation changes.
 */
export class FilteredView {
  indexes: number[] = [];
  /** Bumped whenever `indexes` changes (the array itself is reused). */
  revision = 0;
  private scanned = 0;
  private generation = -1;
  private filterKey = "";

  update(buf: LineBuffer, f: LineFilter, key: string): number[] {
    if (buf.generation !== this.generation || key !== this.filterKey) {
      this.indexes = [];
      this.scanned = 0;
      this.generation = buf.generation;
      this.filterKey = key;
      this.revision++;
    }
    const lines = buf.lines;
    const before = this.indexes.length;
    for (let i = this.scanned; i < lines.length; i++) {
      if (matches(lines[i], f)) this.indexes.push(i);
    }
    this.scanned = lines.length;
    if (this.indexes.length !== before) this.revision++;
    return this.indexes;
  }
}

/**
 * Line count per Unreal category, updated incrementally while lines are only
 * appended, recounted when the buffer generation changes.
 */
export class CategoryCounts {
  private counts = new Map<string, number>();
  private scanned = 0;
  private generation = -1;

  update(buf: LineBuffer): Map<string, number> {
    if (buf.generation !== this.generation) {
      this.counts = new Map();
      this.scanned = 0;
      this.generation = buf.generation;
    }
    const lines = buf.lines;
    for (let i = this.scanned; i < lines.length; i++) {
      const c = lines[i].c;
      if (c) this.counts.set(c, (this.counts.get(c) ?? 0) + 1);
    }
    this.scanned = lines.length;
    return this.counts;
  }

  /** Categories by descending count. */
  sorted(buf: LineBuffer): [string, number][] {
    return [...this.update(buf).entries()].sort((a, b) => b[1] - a[1]);
  }
}

export function filterKey(f: LineFilter): string {
  return `${f.text}\u0000${[...f.hiddenLevels].sort().join()}\u0000${[...f.mutedCategories].sort().join()}`;
}
