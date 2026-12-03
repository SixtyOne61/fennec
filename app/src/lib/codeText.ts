// Reading C++ and C# source text around a position: the identifier under the
// cursor, the scope written before it, `#include` lines. Pure, so it is
// tested without the app.

export interface Identifier {
  name: string;
  /** Scope written before it, without spaces: `N::AFoo` for `N::AFoo::Bar` (`N.AFoo` in C#). */
  qualifier: string;
}

const WORD = /[A-Za-z0-9_]/;

const CPP_SCOPE = /((?:[A-Za-z_]\w*\s*(?:<[^<>]*>)?\s*::\s*)+)$/;
const CSHARP_SCOPE = /((?:[A-Za-z_]\w*\s*(?:<[^<>]*>)?\s*\.\s*)+)$/;

/** Whether `path` is a C# file, where a scope is written with `.`. */
export function isCSharp(path: string): boolean {
  return /\.cs$/i.test(path);
}

/**
 * The identifier at `column` (an index in `line`, between two characters
 * like a cursor) and the scope written before it. `null` on whitespace,
 * punctuation and numbers. `csharp`: the scope is `A.B.` (in C++ a dot is a
 * member access and names no scope).
 */
export function identifierAt(line: string, column: number, csharp = false): Identifier | null {
  let start = Math.min(column, line.length);
  let end = start;
  while (start > 0 && WORD.test(line[start - 1])) start--;
  while (end < line.length && WORD.test(line[end])) end++;
  if (start === end) return null;
  const name = line.slice(start, end);
  if (/^[0-9]/.test(name)) return null;
  // `A::B::` and `TBox<int>::` before the name (`A.B.` in C#).
  const before = (csharp ? CSHARP_SCOPE : CPP_SCOPE).exec(line.slice(0, start));
  const separator = csharp ? /\.$/ : /::$/;
  const qualifier = before ? before[1].replace(/<[^<>]*>/g, "").replace(/\s+/g, "").replace(separator, "") : "";
  return { name, qualifier };
}

/** The path of an `#include "..."` / `#include <...>` line, if the line is one. */
export function includeAt(line: string): string | null {
  const m = /^\s*#\s*include\s*[<"]([^>"]+)[>"]/.exec(line);
  return m ? m[1].trim() : null;
}
