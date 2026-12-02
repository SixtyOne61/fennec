import { describe, expect, it } from "vitest";
import type { FileMatches } from "./ipc";
import { SearchResults, segments, splitPath } from "./searchResults";

function file(path: string, lines: number[], perLine = 1): FileMatches {
  return {
    path,
    lines: lines.map((line) => ({ line, column: 1, text: "x", ranges: [[0, 1]], matches: perLine })),
  };
}

const shape = (r: SearchResults) => r.rows().map((row) => (row.kind === "file" ? `F ${row.path}` : `  ${row.match.line}`));

describe("SearchResults", () => {
  it("lists each file followed by its lines, in arrival order", () => {
    const r = new SearchResults();
    r.add([file("b.h", [3])]);
    r.add([file("a.cpp", [1, 7], 2)]);
    expect(shape(r)).toEqual(["F b.h", "  3", "F a.cpp", "  1", "  7"]);
    expect(r.matches).toBe(5);
    expect(r.fileCount).toBe(2);
    expect(r.rows()[2]).toMatchObject({ kind: "file", matches: 4 });
  });

  it("collapses and expands files", () => {
    const r = new SearchResults();
    r.add([file("a", [1, 2]), file("b", [5])]);
    r.toggle("a");
    expect(shape(r)).toEqual(["F a", "F b", "  5"]);
    expect(r.rows()[0]).toMatchObject({ collapsed: true });
    r.toggleAll();
    expect(shape(r)).toEqual(["F a", "F b"]);
    expect(r.allCollapsed()).toBe(true);
    r.toggleAll();
    expect(shape(r)).toEqual(["F a", "  1", "  2", "F b", "  5"]);
  });

  it("starts over on clear", () => {
    const r = new SearchResults();
    r.add([file("a", [1])]);
    r.toggle("a");
    r.clear();
    r.add([file("a", [1])]);
    expect(shape(r)).toEqual(["F a", "  1"]);
    expect(r.matches).toBe(1);
  });
});

describe("segments", () => {
  it("cuts text around the matches", () => {
    expect(segments("int foo = foo;", [[4, 7], [10, 13]])).toEqual([
      { text: "int ", hit: false },
      { text: "foo", hit: true },
      { text: " = ", hit: false },
      { text: "foo", hit: true },
      { text: ";", hit: false },
    ]);
  });

  it("uses UTF-16 indices, like the backend sends them", () => {
    // "😀" is two UTF-16 units: the backend sends [3, 4] for "x".
    expect(segments("😀 x", [[3, 4]])).toEqual([
      { text: "😀 ", hit: false },
      { text: "x", hit: true },
    ]);
  });

  it("ignores ranges out of the text or overlapping", () => {
    expect(segments("abc", [[0, 2], [1, 3], [5, 9]])).toEqual([
      { text: "ab", hit: true },
      { text: "c", hit: true },
    ]);
    expect(segments("abc", [])).toEqual([{ text: "abc", hit: false }]);
  });
});

describe("splitPath", () => {
  it("splits name and folder", () => {
    expect(splitPath("Source/Game/A.cpp")).toEqual({ name: "A.cpp", dir: "Source/Game" });
    expect(splitPath("A.cpp")).toEqual({ name: "A.cpp", dir: "" });
  });
});
