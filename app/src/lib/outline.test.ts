import { describe, expect, it } from "vitest";
import type { OutlineRow } from "./ipc";
import { filterOutline, isSubsequence, rowAtLine } from "./outline";

const row = (label: string, line: number, depth = 0): OutlineRow => ({
  label,
  kind: "method",
  line,
  column: 0,
  depth,
  isDefinition: true,
});

const rows = [row("AHero", 3), row("Jump", 7, 1), row("Health", 8, 1), row("EMode", 9, 1), row("On", 9, 2), row("AHero::Hit", 20)];

describe("isSubsequence", () => {
  it("matches letters in order, ignoring case", () => {
    expect(isSubsequence("hrj", "AHeroJump")).toBe(true);
    expect(isSubsequence("JUMP", "jump")).toBe(true);
    expect(isSubsequence("pj", "Jump")).toBe(false);
    expect(isSubsequence("", "anything")).toBe(true);
    expect(isSubsequence("a", "")).toBe(false);
  });
});

describe("filterOutline", () => {
  it("keeps every row for an empty query", () => {
    expect(filterOutline(rows, "")).toBe(rows);
    expect(filterOutline(rows, "   ")).toBe(rows);
  });

  it("keeps the rows whose label matches", () => {
    expect(filterOutline(rows, "ju").map((r) => r.label)).toEqual(["Jump"]);
    expect(filterOutline(rows, "hero").map((r) => r.label)).toEqual(["AHero", "AHero::Hit"]);
  });

  it("needs every word", () => {
    expect(filterOutline(rows, "hero hit").map((r) => r.label)).toEqual(["AHero::Hit"]);
    expect(filterOutline(rows, "hero zzz")).toEqual([]);
  });
});

describe("rowAtLine", () => {
  it("selects the symbol the line is in", () => {
    expect(rowAtLine(rows, 1)).toBe(0);
    expect(rowAtLine(rows, 7)).toBe(1);
    expect(rowAtLine(rows, 8)).toBe(2);
    expect(rowAtLine(rows, 15)).toBe(4);
    expect(rowAtLine(rows, 99)).toBe(5);
    expect(rowAtLine([], 5)).toBe(0);
  });
});
