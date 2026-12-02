import { describe, expect, it } from "vitest";
import { highlight, parseQuickOpenQuery, splitPath } from "./quickOpen";

describe("parseQuickOpenQuery", () => {
  it("keeps a plain query as the path", () => {
    expect(parseQuickOpenQuery("  PlayerController ")).toEqual({ path: "PlayerController", line: null, column: null });
  });

  it("reads a :line suffix", () => {
    expect(parseQuickOpenQuery("Player.cpp:42")).toEqual({ path: "Player.cpp", line: 42, column: null });
  });

  it("reads a :line:column suffix", () => {
    expect(parseQuickOpenQuery("Player.cpp:42:7")).toEqual({ path: "Player.cpp", line: 42, column: 7 });
  });

  it("drops a trailing colon with no number (typing in progress)", () => {
    expect(parseQuickOpenQuery("Player.cpp:")).toEqual({ path: "Player.cpp", line: null, column: null });
    expect(parseQuickOpenQuery("Player.cpp:42:")).toEqual({ path: "Player.cpp", line: 42, column: null });
  });

  it("ignores line 0", () => {
    expect(parseQuickOpenQuery("a.h:0")).toEqual({ path: "a.h", line: null, column: null });
  });

  it("uses / as the separator and keeps other colons", () => {
    expect(parseQuickOpenQuery("Source\\Game\\a.h:3")).toEqual({ path: "Source/Game/a.h", line: 3, column: null });
    expect(parseQuickOpenQuery("C:\\x")).toEqual({ path: "C:/x", line: null, column: null });
  });

  it("an empty query or a lone suffix has no path", () => {
    expect(parseQuickOpenQuery("")).toEqual({ path: "", line: null, column: null });
    expect(parseQuickOpenQuery(":12")).toEqual({ path: "", line: 12, column: null });
  });
});

describe("splitPath", () => {
  it("splits the folder from the file name", () => {
    expect(splitPath("Source/Game/Player.h")).toEqual({ dir: "Source/Game", name: "Player.h", nameStart: 12 });
    expect(splitPath("README.md")).toEqual({ dir: "", name: "README.md", nameStart: 0 });
  });
});

describe("highlight", () => {
  it("groups matched characters into runs", () => {
    expect(highlight("Player.h", [0, 1, 6], 0)).toEqual([
      { text: "Pl", hit: true },
      { text: "ayer", hit: false },
      { text: ".", hit: true },
      { text: "h", hit: false },
    ]);
  });

  it("shifts indices by the offset of the part shown", () => {
    // "Game/Player.h": the name starts at 5.
    expect(highlight("Player.h", [0, 5, 6], 5)).toEqual([
      { text: "Pl", hit: true },
      { text: "ayer.h", hit: false },
    ]);
  });

  it("counts characters, not UTF-16 units", () => {
    expect(highlight("é𝄞b", [2], 0)).toEqual([
      { text: "é𝄞", hit: false },
      { text: "b", hit: true },
    ]);
  });

  it("no indices: one plain run", () => {
    expect(highlight("a.h", [], 0)).toEqual([{ text: "a.h", hit: false }]);
    expect(highlight("", [], 0)).toEqual([]);
  });
});
