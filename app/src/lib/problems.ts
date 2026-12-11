// Problems panel: filtering, order, grouping and navigation, kept pure so the
// panel and the F8 / Shift+F8 actions share one visible order.
import type { Problem, ProblemSource, Severity } from "./ipc";

export interface ProblemFilter {
  source: ProblemSource | "all";
  hidden: Set<Severity>;
  text: string;
}

const rank: Record<Severity, number> = { crash: 3, error: 2, warning: 1, info: 0 };

export function matchesProblem(p: Problem, f: ProblemFilter): boolean {
  if (f.source !== "all" && p.source !== f.source) return false;
  if (f.hidden.has(p.diagnostic.severity)) return false;
  const q = f.text.trim().toLowerCase();
  if (!q) return true;
  const d = p.diagnostic;
  return [d.message, d.code ?? "", d.category ?? "", d.location?.file ?? ""].some((s) => s.toLowerCase().includes(q));
}

/** Most severe first, then most recent. */
export function sortProblems(list: Problem[]): Problem[] {
  return [...list].sort((a, b) => rank[b.diagnostic.severity] - rank[a.diagnostic.severity] || b.last_seen - a.last_seen);
}

export interface ProblemGroup {
  /** Full path, or `null` for problems without a file. */
  file: string | null;
  problems: Problem[];
}

/**
 * Groups sorted problems by file. Groups are ordered by their first (most
 * severe) problem; problems without a file come last.
 */
export function groupByFile(sorted: Problem[]): ProblemGroup[] {
  const groups = new Map<string | null, Problem[]>();
  for (const p of sorted) {
    const file = p.diagnostic.location?.file ?? null;
    const g = groups.get(file);
    if (g) g.push(p);
    else groups.set(file, [p]);
  }
  const out = [...groups.entries()].map(([file, problems]) => ({ file, problems }));
  return [...out.filter((g) => g.file !== null), ...out.filter((g) => g.file === null)];
}

/** Problems in the order the panel shows them. */
export function visibleOrder(all: Iterable<Problem>, f: ProblemFilter, grouped: boolean): Problem[] {
  const sorted = sortProblems([...all].filter((p) => matchesProblem(p, f)));
  return grouped ? groupByFile(sorted).flatMap((g) => g.problems) : sorted;
}

/**
 * Next (`dir` 1) or previous (`dir` -1) problem after `current`, wrapping
 * around. With no current problem (or one no longer visible), the first or
 * the last.
 */
export function stepProblem(order: Problem[], current: number | null, dir: 1 | -1): Problem | null {
  if (order.length === 0) return null;
  const i = current == null ? -1 : order.findIndex((p) => p.id === current);
  if (i < 0) return dir === 1 ? order[0] : order[order.length - 1];
  return order[(i + dir + order.length) % order.length];
}

/**
 * The Problems filter as the app keeps it (`app.problemsFilter`): hidden
 * severities as a list, so it stays plain state.
 */
export interface StoredProblemFilter {
  source: ProblemSource | "all";
  hidden: Severity[];
  text: string;
}

const SEVERITIES: Severity[] = ["crash", "error", "warning", "info"];

export function toProblemFilter(f: StoredProblemFilter): ProblemFilter {
  return { source: f.source, hidden: new Set(f.hidden), text: f.text };
}

/**
 * The filter a status bar counter (crash, error, warning) applies: every
 * source, only that severity, the text filter left alone.
 */
export function filterForCounter(current: StoredProblemFilter, severity: Severity): StoredProblemFilter {
  return { source: "all", hidden: SEVERITIES.filter((s) => s !== severity), text: current.text };
}

/**
 * The smallest change to `current` that shows `p`: its source, its severity,
 * the text filter only when `p` does not match it. `null` when `p` already
 * shows.
 */
export function widenToReveal(current: StoredProblemFilter, p: Problem): StoredProblemFilter | null {
  if (matchesProblem(p, toProblemFilter(current))) return null;
  const source = current.source === "all" || current.source === p.source ? current.source : "all";
  const hidden = current.hidden.filter((s) => s !== p.diagnostic.severity);
  const text = matchesProblem(p, { source: "all", hidden: new Set(), text: current.text }) ? current.text : "";
  return { source, hidden, text };
}
