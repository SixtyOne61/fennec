import { describe, expect, it } from "vitest";
import { isErrorLine, lineError, problemText, viewerTargets } from "./explainEntries";
import type { Line, Problem } from "./ipc";

const root = String.raw`C:\Game`;
/** Absolute Windows path of `rel` under the project. */
const abs = (rel: string) => `${root}\\${rel.replace(/\//g, "\\")}`;

const problem = (over: Partial<Problem["diagnostic"]> = {}): Problem => ({
  id: 7,
  source: "build",
  count: 1,
  first_seen: 0,
  last_seen: 0,
  diagnostic: {
    severity: "error",
    code: "C2065",
    message: "'Foo': undeclared identifier",
    location: { file: abs("Source/A.cpp"), line: 12, column: 5 },
    category: null,
    assets: [],
    details: [],
    ...over,
  },
});

describe("viewer menu per file type", () => {
  it("offers the symbol and the file for C++ and C#", () => {
    for (const name of ["A.cpp", "A.h", "A.hpp", "A.inl", "A.cc", "A.CS", "A.cs"]) {
      expect(viewerTargets(root, abs(`Source/${name}`), 42).map((t) => t.kind)).toEqual(["symbol", "file"]);
    }
    expect(viewerTargets(root, abs("Source/A.cpp"), 42)[0]).toEqual({ kind: "symbol", file: "Source/A.cpp", line: 42 });
  });

  it("offers the file only for other text files", () => {
    for (const name of ["Game.uproject", "Build.ini", "README.md", "A.Build.cs.txt", "script.py", "Makefile"]) {
      expect(viewerTargets(root, abs(name), 1)).toEqual([{ kind: "file", file: name }]);
    }
  });

  it("offers nothing outside the project or without one", () => {
    expect(viewerTargets(root, String.raw`C:\UE\Engine\Source\Actor.h`, 3)).toEqual([]);
    expect(viewerTargets(null, abs("Source/A.cpp"), 3)).toEqual([]);
  });
});

describe("error entries", () => {
  it("shows the ✨ on error and crash lines only", () => {
    const line = (l: Line["l"]): Line => ({ t: "x", l });
    expect(["e", "f"].every((l) => isErrorLine(line(l as Line["l"])))).toBe(true);
    expect(["v", "l", "d", "w", "c", "i"].some((l) => isErrorLine(line(l as Line["l"])))).toBe(false);
  });

  it("writes a problem with its location first, as MSVC does", () => {
    expect(problemText(problem({ details: ["  see A.h(3)"] }))).toBe(abs("Source/A.cpp") + "(12): error C2065: 'Foo': undeclared identifier\n  see A.h(3)");
    expect(problemText(problem({ location: null, code: null, message: "LogBlueprint: Error: Accessed None", assets: ["/Game/BP_Foo"] }))).toBe(
      "LogBlueprint: Error: Accessed None\n/Game/BP_Foo",
    );
  });

  it("explains a console line through its problem when it has one", () => {
    const line: Line = { t: "A.cpp(12): error C2065: 'Foo': undeclared identifier", l: "e", p: 7 };
    expect(lineError(line, problem())).toEqual({ kind: "error", message: problemText(problem()) });
    expect(lineError({ t: "LogTemp: Error: boom", l: "e" }, undefined)).toEqual({ kind: "error", message: "LogTemp: Error: boom" });
  });
});
