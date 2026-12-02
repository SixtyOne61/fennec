// Ctrl+P (quick open): query parsing and result display. Matching is done
// in Rust (`fuzzy_query`); this module stays pure for tests.

export interface QuickOpenQuery {
  /** What is matched against relative paths, `/`-separated. */
  path: string;
  /** 1-based line from a `:42` suffix. */
  line: number | null;
  column: number | null;
}

/**
 * `Player.cpp:42` opens at line 42, `Player.cpp:42:7` at column 7. A colon
 * with no number yet (`Player.cpp:`) is dropped, so results do not flicker
 * while typing. `\` is read as `/`.
 */
export function parseQuickOpenQuery(raw: string): QuickOpenQuery {
  const q = raw.trim().replace(/\\/g, "/");
  const m = /^(.*?):(\d*)(?::(\d*))?$/.exec(q);
  if (!m) return { path: q, line: null, column: null };
  const num = (s: string | undefined) => {
    const n = s ? parseInt(s, 10) : 0;
    return n > 0 ? n : null;
  };
  const line = num(m[2]);
  return { path: m[1].trim(), line, column: line ? num(m[3]) : null };
}

/** Folder and file name of a relative path; `nameStart` counts characters. */
export function splitPath(path: string): { dir: string; name: string; nameStart: number } {
  const i = path.lastIndexOf("/");
  if (i < 0) return { dir: "", name: path, nameStart: 0 };
  const dir = path.slice(0, i);
  return { dir, name: path.slice(i + 1), nameStart: Array.from(dir).length + 1 };
}

export interface Run {
  text: string;
  hit: boolean;
}

/**
 * Splits `text` into matched and unmatched runs. `indices` are character
 * positions in the whole path; `offset` is where `text` starts in it.
 */
export function highlight(text: string, indices: number[], offset: number): Run[] {
  const hits = new Set(indices);
  const runs: Run[] = [];
  let i = offset;
  for (const ch of text) {
    const hit = hits.has(i++);
    const last = runs[runs.length - 1];
    if (last && last.hit === hit) last.text += ch;
    else runs.push({ text: ch, hit });
  }
  return runs;
}
