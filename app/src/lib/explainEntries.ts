// Where "Explain" is offered and what it sends: the viewer's menu, a Problems
// row, an error line of the console. Pure, so it is tested without the app.
import { relativeTo } from "./fileTree";
import type { ExplainTarget, Line, Problem } from "./ipc";

/** Files whose definitions the index knows: C++ and C#. */
const CODE = /\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|ipp|cs)$/i;

/** Lines `startLine..=endLine` (from 1) of the viewer's selection. */
export interface LineRange {
  startLine: number;
  endLine: number;
}

/**
 * The whole lines a selection covers: from the line of `from` to the line of
 * `to`, except that a selection ending at the very start of a line (a
 * triple-click, or lines selected with Shift+Down) does not take that line.
 * `null` for an empty selection. `lineOf(pos)` gives the line (from 1) and
 * its start offset.
 */
export function selectedLines(from: number, to: number, lineOf: (pos: number) => { number: number; from: number }): LineRange | null {
  if (from === to) return null;
  const [a, b] = from < to ? [from, to] : [to, from];
  const start = lineOf(a).number;
  const last = lineOf(b);
  const endLine = last.from === b && last.number > start ? last.number - 1 : last.number;
  return { startLine: start, endLine };
}

/** The engine path (`Engine/Source/...`, `Engine/Plugins/...`) of an engine file opened in the viewer. */
const ENGINE_PATH = /[\\/](Engine[\\/](?:Source|Plugins)[\\/].+)$/i;

/**
 * A file the backend can read, as it names it: relative to the project root,
 * else `Engine/...` for an engine file while the engine headers are attached
 * (`engine`). `null` outside both.
 */
export function explainFile(root: string | null, path: string, engine: boolean): string | null {
  const rel = root ? relativeTo(root, path) : null;
  if (rel) return rel;
  if (!root || !engine) return null;
  const m = ENGINE_PATH.exec(path);
  return m ? m[1].replace(/\\/g, "/") : null;
}

/**
 * What the viewer's menu offers for the file `path` (absolute) at `line`:
 * the selection first when there is one, then the symbol and the file for
 * C++ and C#, the selection and the file only for other text files. An
 * engine header counts while its headers are attached (`engine`); nothing
 * for other files outside the project.
 */
export function viewerTargets(
  root: string | null,
  path: string,
  line: number,
  opts: { selection?: LineRange | null; engine?: boolean } = {},
): ExplainTarget[] {
  const file = explainFile(root, path, opts.engine ?? false);
  if (!file) return [];
  const out: ExplainTarget[] = [];
  if (opts.selection) out.push({ kind: "selection", file, ...opts.selection });
  if (CODE.test(file)) out.push({ kind: "symbol", file, line });
  out.push({ kind: "file", file });
  return out;
}

/** A console line the ✨ button shows on: an error or a crash, whatever printed it (UBT, MSBuild, Unreal log). */
export function isErrorLine(line: Line): boolean {
  return line.l === "e" || line.l === "f";
}

/**
 * A problem as the error explanation reads it: the location first, written
 * `file(line):` like MSVC so the backend finds it, then the message, the
 * assets and the log lines that came with it.
 */
export function problemText(p: Problem): string {
  const d = p.diagnostic;
  const code = d.code ? `${d.code}: ` : "";
  const head = d.location ? `${d.location.file}(${d.location.line}): ${d.severity} ${code}${d.message}` : `${code}${d.message}`;
  return [head, ...d.assets, ...d.details].join("\n");
}

/** What an error line of the console explains: its problem when it has one (location, details), else the line. */
export function lineError(line: Line, problem: Problem | undefined): ExplainTarget {
  return { kind: "error", message: problem ? problemText(problem) : line.t };
}
