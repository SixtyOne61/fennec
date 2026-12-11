import type { Line } from "./ipc";

/** Lines kept per pane. Older lines are dropped in chunks. */
export const MAX_LINES = 50_000;
const DROP_CHUNK = 5_000;
/**
 * Characters kept per pane, on top of the line cap: lines can be long, and a
 * pane left open for hours must not grow without bound.
 */
export const MAX_CHARS = 8_000_000;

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
  /** Bumped on clear only (not on trim): remembered lines are gone for good. */
  epoch = 0;

  /** Sum of the text lengths of `lines`. */
  chars = 0;

  push(lines: Line[]) {
    for (const l of lines) {
      this.lines.push(l);
      this.chars += l.t.length;
    }
    let drop = 0;
    if (this.lines.length > MAX_LINES) drop = this.lines.length - MAX_LINES + DROP_CHUNK;
    if (this.chars > MAX_CHARS) {
      // Drop from the oldest until a quarter of the budget is free.
      let freed = 0;
      const goal = this.chars - MAX_CHARS * 0.75;
      let n = 0;
      while (n < this.lines.length - 1 && freed < goal) freed += this.lines[n++].t.length;
      drop = Math.max(drop, n);
    }
    if (drop > 0) {
      for (const l of this.lines.splice(0, drop)) this.chars -= l.t.length;
      this.generation++;
    }
    this.version++;
  }

  clear() {
    this.lines = [];
    this.chars = 0;
    this.generation++;
    this.epoch++;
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

/**
 * First visible line after `seen`, the last line the user saw (a reference:
 * the buffer drops old lines in chunks, so an index would not survive).
 * `null`, or a line that was trimmed away, means nothing is remembered and
 * every line is new. `indexes` are the visible lines (ascending). Scans from
 * the end, where the new lines are; it runs when the user comes back, never
 * per batch.
 */
export function firstUnseen(lines: Line[], indexes: number[], seen: Line | null): Line | null {
  let seenAt = -1;
  if (seen) {
    for (let i = lines.length - 1; i >= 0; i--) {
      if (lines[i] === seen) {
        seenAt = i;
        break;
      }
    }
  }
  // Binary search: first visible index after the seen line.
  let lo = 0;
  let hi = indexes.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (indexes[mid] > seenAt) hi = mid;
    else lo = mid + 1;
  }
  return lo < indexes.length ? lines[indexes[lo]] : null;
}

/**
 * "New" divider of one pane: one line reference at a time. While the pane is
 * away it holds the last line seen; once the user is back, the line the
 * divider goes above. Not reactive: the console redraws on its own version.
 */
export class NewMarker {
  private seen: Line | null = null;
  private seenEpoch = 0;
  /** The pane was left at least once: a first visit marks nothing. */
  private left = false;
  /** The line the divider is drawn above, or null. */
  line: Line | null = null;

  /** The pane stops being seen (tab left, window blurred). */
  leave(buf: LineBuffer) {
    this.line = null;
    this.left = true;
    this.seen = buf.lines.length ? buf.lines[buf.lines.length - 1] : null;
    this.seenEpoch = buf.epoch;
  }

  /** The pane is seen again; `indexes` are its visible lines. */
  enter(buf: LineBuffer, indexes: number[]) {
    if (!this.left) return;
    const seen = buf.epoch === this.seenEpoch ? this.seen : null;
    this.seen = null;
    this.line = firstUnseen(buf.lines, indexes, seen);
  }

  /** The pane was cleared while shown. */
  reset() {
    this.seen = null;
    this.line = null;
  }
}

/** Tab width of the console rows (CSS default `tab-size`). */
export const TAB_SIZE = 8;

/**
 * Columns `text` takes in a monospaced row (`white-space: pre`): tabs go to
 * the next tab stop. Wide glyphs count as one column, so a CJK line is
 * underestimated; the console's lines are ASCII nearly always.
 */
export function displayColumns(text: string, tabSize = TAB_SIZE): number {
  let col = 0;
  for (let i = 0; i < text.length; i++) {
    if (text.charCodeAt(i) === 9) col += tabSize - (col % tabSize);
    else col++;
  }
  return col;
}

/** The row cuts `text`: it needs more than `width` pixels at `charWidth` per column. */
export function isCut(text: string, charWidth: number, width: number): boolean {
  // Cheap reject before counting tabs: even at the widest tab expansion.
  if (charWidth <= 0 || width <= 0) return false;
  if (text.length * TAB_SIZE * charWidth <= width) return false;
  return displayColumns(text) * charWidth > width;
}

/** Most characters a cut row shows in its tooltip. */
export const TITLE_MAX = 400;

/** Tooltip of a cut row: its full text, capped at `max` characters. */
export function lineTitle(text: string, max = TITLE_MAX): string {
  return text.length <= max ? text : `${text.slice(0, max - 1)}…`;
}
