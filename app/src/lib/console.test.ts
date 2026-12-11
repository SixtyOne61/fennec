import { describe, expect, it } from "vitest";
import { CategoryCounts, FilteredView, LineBuffer, NewMarker, displayColumns, firstUnseen, isCut, lineTitle, MAX_CHARS, MAX_LINES, filterKey, type LineFilter } from "./console";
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

  it("caps the total text, dropping the oldest lines first", () => {
    const b = new LineBuffer();
    const big = "x".repeat(4096);
    const n = Math.ceil(MAX_CHARS / big.length) + 50;
    for (let i = 0; i < n; i += 100) b.push(Array.from({ length: Math.min(100, n - i) }, () => line(big)));
    expect(b.chars).toBeLessThanOrEqual(MAX_CHARS);
    expect(b.chars).toBe(b.lines.length * big.length);
    expect(b.generation).toBeGreaterThan(0);
  });

  it("resets the char count on clear", () => {
    const b = new LineBuffer();
    b.push([line("abc")]);
    b.clear();
    expect(b.chars).toBe(0);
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

describe("CategoryCounts", () => {
  it("counts incrementally and recounts after a clear", () => {
    const b = new LineBuffer();
    const c = new CategoryCounts();
    b.push([line("a", "l", "LogA"), line("b", "l", "LogB"), line("c", "l", "LogA"), line("d")]);
    expect(c.sorted(b)).toEqual([["LogA", 2], ["LogB", 1]]);
    b.push([line("e", "l", "LogB"), line("f", "l", "LogB")]);
    expect(c.sorted(b)).toEqual([["LogB", 3], ["LogA", 2]]);
    b.clear();
    b.push([line("g", "l", "LogC")]);
    expect(c.sorted(b)).toEqual([["LogC", 1]]);
  });

  it("only counts the lines kept after a trim", () => {
    const b = new LineBuffer();
    const c = new CategoryCounts();
    b.push([line("old", "l", "LogOld")]);
    c.update(b);
    b.push(Array.from({ length: MAX_LINES }, (_, i) => line(String(i), "l", "LogNew")));
    const counts = c.update(b);
    expect(counts.has("LogOld")).toBe(false);
    expect(counts.get("LogNew")).toBe(b.lines.length);
  });
});

describe("FilteredView revision", () => {
  it("changes when the visible indexes change, not otherwise", () => {
    const b = new LineBuffer();
    const v = new FilteredView();
    const f: LineFilter = { text: "", hiddenLevels: new Set(["v"]), mutedCategories: new Set() };
    v.update(b, f, filterKey(f));
    const r0 = v.revision;
    b.push([line("hidden", "v")]);
    v.update(b, f, filterKey(f));
    expect(v.revision).toBe(r0);
    b.push([line("shown")]);
    v.update(b, f, filterKey(f));
    expect(v.revision).toBeGreaterThan(r0);
  });
});

describe("NewMarker", () => {
  const all = (b: LineBuffer) => b.lines.map((_, i) => i);
  const fill = (b: LineBuffer, n: number, p = "a") => b.push(Array.from({ length: n }, (_, i) => line(p + i)));

  it("goes above the first line that arrived while away", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 3);
    m.leave(b);
    fill(b, 2, "n");
    m.enter(b, all(b));
    expect(m.line).toBe(b.lines[3]);
  });

  it("marks nothing on a first visit (the pane was never left)", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 3);
    m.enter(b, all(b));
    expect(m.line).toBeNull();
  });

  it("has no marker when nothing is new", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 3);
    m.leave(b);
    m.enter(b, all(b));
    expect(m.line).toBeNull();
  });

  it("treats everything as new when the pane was empty", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    m.leave(b);
    fill(b, 2);
    m.enter(b, all(b));
    expect(m.line).toBe(b.lines[0]);
  });

  it("skips lines hidden by the filter", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 2);
    m.leave(b);
    b.push([line("v1", "v"), line("e1", "e"), line("v2", "v")]);
    const view = new FilteredView();
    const f = { ...noFilter(), hiddenLevels: new Set(["v"]) };
    m.enter(b, view.update(b, f, filterKey(f)));
    expect(m.line).toBe(b.lines[3]);
    // Only hidden lines arrived: no marker.
    m.leave(b);
    b.push([line("v3", "v")]);
    m.enter(b, view.update(b, f, filterKey(f)));
    expect(m.line).toBeNull();
  });

  it("goes above the first line kept when the seen line was trimmed", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 10);
    m.leave(b);
    fill(b, MAX_LINES + 5, "n");
    expect(b.generation).toBeGreaterThan(0);
    m.enter(b, all(b));
    expect(m.line).toBe(b.lines[0]);
  });

  it("is dropped when the pane is cleared", () => {
    const b = new LineBuffer();
    const m = new NewMarker();
    fill(b, 3);
    m.leave(b);
    fill(b, 1, "n");
    m.enter(b, all(b));
    expect(m.line).not.toBeNull();
    b.clear();
    m.reset();
    expect(m.line).toBeNull();
    // Cleared while away: the remembered line is gone, everything is new.
    fill(b, 2);
    m.leave(b);
    b.clear();
    fill(b, 2, "z");
    m.enter(b, all(b));
    expect(m.line).toBe(b.lines[0]);
  });

  it("firstUnseen tolerates an unknown seen line", () => {
    const b = new LineBuffer();
    fill(b, 2);
    expect(firstUnseen(b.lines, all(b), line("other"))).toBe(b.lines[0]);
  });
});

describe("long lines", () => {
  it("counts tabs to the next tab stop", () => {
    expect(displayColumns("abc")).toBe(3);
    expect(displayColumns("\tx")).toBe(9);
    expect(displayColumns("abc\tx")).toBe(9);
    expect(displayColumns("abcdefgh\tx")).toBe(17);
  });

  it("tells whether a row cuts its text", () => {
    expect(isCut("x".repeat(100), 7, 700)).toBe(false);
    expect(isCut("x".repeat(101), 7, 700)).toBe(true);
    expect(isCut("\t".repeat(13), 7, 700)).toBe(true);
    expect(isCut("x".repeat(500), 0, 700)).toBe(false);
    expect(isCut("x".repeat(500), 7, 0)).toBe(false);
  });

  it("caps the tooltip text", () => {
    expect(lineTitle("short")).toBe("short");
    const t = lineTitle("y".repeat(1000), 10);
    expect(t).toHaveLength(10);
    expect(t.endsWith("…")).toBe(true);
    expect(lineTitle("z".repeat(10), 10)).toBe("z".repeat(10));
  });
});
