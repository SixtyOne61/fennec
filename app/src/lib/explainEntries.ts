// Where "Explain" is offered and what it sends: the viewer's menu, a Problems
// row, an error line of the console. Pure, so it is tested without the app.
import { relativeTo } from "./fileTree";
import type { ExplainTarget, Line, Problem } from "./ipc";

/** Files whose definitions the index knows: C++ and C#. */
const CODE = /\.(c|cc|cpp|cxx|h|hh|hpp|hxx|inl|ipp|cs)$/i;

/**
 * What the viewer's menu offers for the file `path` (absolute) at `line`:
 * the symbol and the file for C++ and C#, the file only for other text
 * files, nothing for a file outside the project (an engine header: the
 * backend reads project files only).
 */
export function viewerTargets(root: string | null, path: string, line: number): ExplainTarget[] {
  const file = root ? relativeTo(root, path) : null;
  if (!file) return [];
  const whole: ExplainTarget = { kind: "file", file };
  return CODE.test(file) ? [{ kind: "symbol", file, line }, whole] : [whole];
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
