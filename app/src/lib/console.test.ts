import { describe, expect, it } from "vitest";
import { FilteredView, LineBuffer, MAX_LINES, filterKey, type LineFilter } from "./console";
import type { Line } from "./ipc";

const line = (t: string, l: Line["l"] = "l", c?: string): Line => ({ t, l, c });
const noFilter = (): LineFilter => ({ text: "", hiddenLevels: new Set(), mutedCategories: new Set() });

describe("LineBuffer", () => {
  it("caps the number of lines and bumps the generation when trimming", () => {
    const b = new LineBuffer();
    b.push(Array.from({ length: MAX_LINES + 10 }, (_, i) => line(String(i))));
    expect(b.lines.length).toBeLessThanOrEqual(MAX_LINES);
    expect(b.generation).toBe(1);
    expect(b.lines.at(-1)!.t).toBe(String(MAX_LINES + 9));
  });
});

describe("FilteredView", () => {
  it("filters by level, category and text, incrementally", () => {
    const b = new LineBuffer();
    const v = new FilteredView();
    const f: LineFilter = { text: "", hiddenLevels: new Set(["v"]), mutedCategories: new Set(["LogStreaming"]) };
    b.push([line("a", "v"), line("b", "l", "LogStreaming"), line("c", "e", "LogTemp")]);
    expect(v.update(b, f, filterKey(f))).toEqual([2]);
    b.push([line("d", "w")]);
    expect(v.update(b, f, filterKey(f))).toEqual([2, 3]);
    const g = { ...f, text: "D" };
    expect(v.update(b, g, filterKey(g))).toEqual([3]);
  });

  it("rebuilds after a clear", () => {
    const b = new LineBuffer();
    const v = new FilteredView();
    const f = noFilter();
    b.push([line("a"), line("b")]);
    v.update(b, f, filterKey(f));
    b.clear();
    b.push([line("c")]);
    expect(v.update(b, f, filterKey(f))).toEqual([0]);
  });
});
