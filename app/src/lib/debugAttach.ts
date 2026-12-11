// "Attach to process…" (module `debug`): filtering the processes the
// backend lists. Pure, tested in `debugAttach.test.ts`.

import type { DebugProcess } from "./ipc";

/** 0: runs the project's code; 1: another editor; 2: the rest (the backend's order). */
export function processGroup(p: DebugProcess): number {
  if (p.project) return 0;
  if (p.editor) return 1;
  return 2;
}

/** Subsequence match ("ued" matches "UnrealEditor.exe"), 0 when it does not match; a start or a whole word scores more. */
function score(text: string, query: string): number {
  const l = text.toLowerCase();
  const q = query.toLowerCase();
  if (l.includes(q)) return 100 + (l.startsWith(q) ? 50 : 0) - l.indexOf(q);
  let pos = 0;
  let s = 0;
  for (const ch of q) {
    const i = l.indexOf(ch, pos);
    if (i < 0) return 0;
    s += i === pos ? 2 : 1;
    pos = i + 1;
  }
  return s;
}

/** Best match of `query` on the name, the window title or the PID (exact digits). */
export function processScore(p: DebugProcess, query: string): number {
  const q = query.trim();
  if (!q) return 1;
  if (/^\d+$/.test(q) && String(p.pid).startsWith(q)) return 200 + (String(p.pid) === q ? 100 : 0);
  return Math.max(score(p.name, q), p.title ? score(p.title, q) : 0);
}

/**
 * The processes matching `query`: the project's and the editors stay
 * first, then the rest; within a group, the best matches first (the
 * backend's order without a query).
 */
export function filterProcesses(list: readonly DebugProcess[], query: string): DebugProcess[] {
  return list
    .map((p, i) => ({ p, i, s: processScore(p, query) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => processGroup(a.p) - processGroup(b.p) || b.s - a.s || a.i - b.i)
    .map((x) => x.p);
}
