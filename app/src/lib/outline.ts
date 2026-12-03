// File outline (Ctrl+Shift+O): filtering the rows as the user types.
import type { OutlineRow } from "./ipc";

/** Whether the letters of `query` appear in `text` in order, ignoring case. */
export function isSubsequence(query: string, text: string): boolean {
  const q = query.toLowerCase();
  const s = text.toLowerCase();
  let i = 0;
  for (const ch of s) {
    if (ch === q[i]) i++;
    if (i === q.length) return true;
  }
  return q.length === 0;
}

/**
 * The rows matching `query` (words separated by spaces, all must match as
 * an in-order subsequence of the label). A row stays when it matches; its
 * indentation is kept so the list still reads as an outline.
 */
export function filterOutline(rows: OutlineRow[], query: string): OutlineRow[] {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return rows;
  return rows.filter((r) => words.every((w) => isSubsequence(w, r.label)));
}

/**
 * The row to select when the picker opens: the last one that starts at or
 * before `line` (the symbol the cursor is in), or the first row.
 */
export function rowAtLine(rows: OutlineRow[], line: number): number {
  let found = 0;
  rows.forEach((r, i) => {
    if (r.line <= line) found = i;
  });
  return found;
}
