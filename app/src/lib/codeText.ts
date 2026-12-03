// Reading C++ source text around a position: the identifier under the
// cursor, the scope written before it, `#include` lines. Pure, so it is
// tested without the app.

export interface Identifier {
  name: string;
  /** Scope written before it, without spaces: `N::AFoo` for `N::AFoo::Bar`. */
  qualifier: string;
}

const WORD = /[A-Za-z0-9_]/;

/**
 * The identifier at `column` (an index in `line`, between two characters
 * like a cursor) and the scope written before it. `null` on whitespace,
 * punctuation and numbers.
 */
export function identifierAt(line: string, column: number): Identifier | null {
  let start = Math.min(column, line.length);
  let end = start;
  while (start > 0 && WORD.test(line[start - 1])) start--;
  while (end < line.length && WORD.test(line[end])) end++;
  if (start === end) return null;
  const name = line.slice(start, end);
  if (/^[0-9]/.test(name)) return null;
  // `A::B::` and `TBox<int>::` before the name.
  const before = /((?:[A-Za-z_]\w*\s*(?:<[^<>]*>)?\s*::\s*)+)$/.exec(line.slice(0, start));
  const qualifier = before ? before[1].replace(/<[^<>]*>/g, "").replace(/\s+/g, "").replace(/::$/, "") : "";
  return { name, qualifier };
}

/** The path of an `#include "..."` / `#include <...>` line, if the line is one. */
export function includeAt(line: string): string | null {
  const m = /^\s*#\s*include\s*[<"]([^>"]+)[>"]/.exec(line);
  return m ? m[1].trim() : null;
}
