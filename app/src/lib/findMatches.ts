// Matches of the file viewer's find bar: counted once per query, shared by
// the bar (count, next/previous) and the ruler beside the scrollbar.
import { getSearchQuery, type SearchQuery } from "@codemirror/search";
import type { EditorState, Text } from "@codemirror/state";

export interface Match {
  from: number;
  to: number;
}

/** Past this many matches the count shows "N+" and the ruler stops there. */
export const MAX_MATCHES = 5000;

let cache: { doc: Text; query: SearchQuery; matches: Match[] } | null = null;

/** The matches of the state's search query, in document order (at most MAX_MATCHES). */
export function matchesOf(state: EditorState): Match[] {
  const query = getSearchQuery(state);
  if (!query.search || !query.valid) return [];
  if (cache && cache.doc === state.doc && cache.query.eq(query)) return cache.matches;
  const matches: Match[] = [];
  const cursor = query.getCursor(state);
  for (let r = cursor.next(); !r.done && matches.length < MAX_MATCHES; r = cursor.next()) {
    matches.push({ from: r.value.from, to: r.value.to });
  }
  cache = { doc: state.doc, query, matches };
  return matches;
}

/** Index of the match that is exactly the selection, else -1. */
export function currentIndex(matches: Match[], from: number, to: number): number {
  let lo = 0;
  let hi = matches.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const m = matches[mid];
    if (m.from === from && m.to === to) return mid;
    if (m.from < from || (m.from === from && m.to < to)) lo = mid + 1;
    else hi = mid - 1;
  }
  return -1;
}

/** First match starting at or after `pos`, wrapping to the first one; -1 if none. */
export function firstFrom(matches: Match[], pos: number): number {
  if (!matches.length) return -1;
  const i = matches.findIndex((m) => m.from >= pos);
  return i < 0 ? 0 : i;
}

/**
 * The match after (`dir` 1) or before (`dir` -1) the selection, wrapping
 * around the document; -1 if none.
 */
export function stepFrom(matches: Match[], from: number, to: number, dir: 1 | -1): number {
  const n = matches.length;
  if (!n) return -1;
  const cur = currentIndex(matches, from, to);
  if (cur >= 0) return (cur + dir + n) % n;
  if (dir === 1) return firstFrom(matches, from);
  for (let i = n - 1; i >= 0; i--) if (matches[i].from < from) return i;
  return n - 1;
}
