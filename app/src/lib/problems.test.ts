import { describe, expect, it } from "vitest";
import type { Problem, Severity } from "./ipc";
import {
  filterForCounter,
  groupByFile,
  matchesProblem,
  stepProblem,
  toProblemFilter,
  visibleOrder,
  widenToReveal,
  type ProblemFilter,
  type StoredProblemFilter,
} from "./problems";

function problem(id: number, severity: Severity, message: string, file: string | null = null, extra: Partial<Problem["diagnostic"]> = {}): Problem {
  return {
    id,
    source: "build",
    diagnostic: {
      severity,
      code: null,
      message,
      location: file ? { file, line: 1, column: null } : null,
      category: null,
      assets: [],
      details: [],
      ...extra,
    },
    count: 1,
    first_seen: id,
    last_seen: id,
  };
}

const all = (): ProblemFilter => ({ source: "all", hidden: new Set(), text: "" });

describe("matchesProblem", () => {
  it("filters text on message, file, category and code, ignoring case", () => {
    const p = problem(1, "error", "Unresolved external", "C:\\Game\\Ship.cpp", { category: "Ensure", code: "LNK2019" });
    for (const text of ["unresolved", "ship.cpp", "ensure", "lnk2019"]) {
      expect(matchesProblem(p, { ...all(), text })).toBe(true);
    }
    expect(matchesProblem(p, { ...all(), text: "health" })).toBe(false);
  });

  it("applies source and severity filters", () => {
    const p = problem(1, "warning", "x");
    expect(matchesProblem(p, { ...all(), source: "editor" })).toBe(false);
    expect(matchesProblem(p, { ...all(), hidden: new Set(["warning"]) })).toBe(false);
  });
});

describe("groupByFile", () => {
  it("groups by file, ordered by the most severe problem, files first", () => {
    const sorted = [
      problem(1, "crash", "a", "B.cpp"),
      problem(2, "error", "b"),
      problem(3, "error", "c", "A.cpp"),
      problem(4, "warning", "d", "B.cpp"),
    ];
    expect(groupByFile(sorted).map((g) => [g.file, g.problems.map((p) => p.id)])).toEqual([
      ["B.cpp", [1, 4]],
      ["A.cpp", [3]],
      [null, [2]],
    ]);
  });
});

describe("visibleOrder and stepProblem", () => {
  const list = [problem(1, "warning", "w", "A.cpp"), problem(2, "error", "e1", "B.cpp"), problem(3, "error", "e2", "A.cpp")];

  it("orders by severity then recency, or by group", () => {
    expect(visibleOrder(list, all(), false).map((p) => p.id)).toEqual([3, 2, 1]);
    expect(visibleOrder(list, all(), true).map((p) => p.id)).toEqual([3, 1, 2]);
  });

  it("steps forward and back with wrap-around", () => {
    const order = visibleOrder(list, all(), false);
    expect(stepProblem(order, null, 1)?.id).toBe(3);
    expect(stepProblem(order, null, -1)?.id).toBe(1);
    expect(stepProblem(order, 3, 1)?.id).toBe(2);
    expect(stepProblem(order, 1, 1)?.id).toBe(3);
    expect(stepProblem(order, 3, -1)?.id).toBe(1);
    expect(stepProblem(order, 99, 1)?.id).toBe(3);
    expect(stepProblem([], null, 1)).toBeNull();
  });
});

describe("filterForCounter", () => {
  it("shows one severity from every source and keeps the text", () => {
    const f = filterForCounter({ source: "editor", hidden: ["error"], text: "ship" }, "error");
    expect(f).toEqual({ source: "all", hidden: ["crash", "warning", "info"], text: "ship" });
  });

  it("after the crash filter, the error counter shows errors", () => {
    const crashes = filterForCounter({ source: "all", hidden: [], text: "" }, "crash");
    const errors = filterForCounter(crashes, "error");
    expect(visibleOrder([problem(1, "error", "e"), problem(2, "crash", "c")], toProblemFilter(errors), false).map((p) => p.id)).toEqual([1]);
  });
});

describe("widenToReveal", () => {
  const base: StoredProblemFilter = { source: "all", hidden: [], text: "" };

  it("changes nothing when the problem already shows", () => {
    expect(widenToReveal({ ...base, hidden: ["warning"], text: "unres" }, problem(1, "error", "Unresolved"))).toBeNull();
  });

  it("opens the source only when it hides the problem", () => {
    const p = problem(1, "error", "x");
    expect(widenToReveal({ ...base, source: "editor" }, p)).toEqual({ ...base, source: "all" });
    expect(widenToReveal({ ...base, source: "build", hidden: ["error"] }, p)).toEqual({ ...base, source: "build" });
  });

  it("shows the problem's severity and keeps the other hidden ones", () => {
    expect(widenToReveal({ ...base, hidden: ["error", "warning", "info"] }, problem(1, "error", "x"))).toEqual({ ...base, hidden: ["warning", "info"] });
  });

  it("clears the text only when the problem does not match it", () => {
    expect(widenToReveal({ ...base, text: "editor" }, problem(1, "error", "Unresolved"))).toEqual(base);
    expect(widenToReveal({ ...base, source: "run", text: "unres" }, problem(1, "error", "Unresolved"))).toEqual({ ...base, source: "all", text: "unres" });
  });

  it("the widened filter shows the problem", () => {
    const p = problem(1, "crash", "boom");
    const f = widenToReveal({ source: "editor", hidden: ["crash"], text: "zzz" }, p)!;
    expect(matchesProblem(p, toProblemFilter(f))).toBe(true);
  });
});
