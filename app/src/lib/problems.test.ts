import { describe, expect, it } from "vitest";
import type { Problem, Severity } from "./ipc";
import { groupByFile, matchesProblem, stepProblem, visibleOrder, type ProblemFilter } from "./problems";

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
