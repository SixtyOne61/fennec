import { describe, expect, it } from "vitest";
import {
  EMPTY_HISTORY,
  MAX_HISTORY,
  back,
  canGoBack,
  canGoForward,
  current,
  forward,
  push,
  type Location,
  type NavHistory,
} from "./navHistory";

const at = (path: string, line: number | null = null): Location => ({ path, line });

function pushAll(locs: Location[], h: NavHistory = EMPTY_HISTORY): NavHistory {
  return locs.reduce((acc, l) => push(acc, l), h);
}

const lines = (h: NavHistory) => h.entries.map((e) => `${e.path}:${e.line ?? "-"}`);

describe("push", () => {
  it("records each navigation and makes it current", () => {
    const h = pushAll([at("A", 1), at("B", 2)]);
    expect(lines(h)).toEqual(["A:1", "B:2"]);
    expect(current(h)).toEqual(at("B", 2));
    expect(canGoBack(h)).toBe(true);
    expect(canGoForward(h)).toBe(false);
  });

  it("merges a navigation identical to the current entry", () => {
    const h = pushAll([at("C:/p/A.cpp", 10), at("c:\\P\\a.CPP", 10)]);
    expect(h.entries).toHaveLength(1);
    expect(current(h)?.path).toBe("C:/p/A.cpp");
  });

  it("keeps two navigations to different lines of the same file", () => {
    const h = pushAll([at("A", 10), at("A", 20)]);
    expect(lines(h)).toEqual(["A:10", "A:20"]);
  });

  it("does not merge entries that are not consecutive", () => {
    const h = pushAll([at("A", 1), at("B", 1), at("A", 1)]);
    expect(lines(h)).toEqual(["A:1", "B:1", "A:1"]);
  });

  it("clears the forward entries on a new navigation", () => {
    let h = pushAll([at("A"), at("B"), at("C")]);
    h = back(back(h));
    h = push(h, at("D"));
    expect(lines(h)).toEqual(["A:-", "D:-"]);
    expect(canGoForward(h)).toBe(false);
  });

  it("keeps the forward entries when the navigation lands on the current entry", () => {
    let h = pushAll([at("A", 1), at("B", 1)]);
    h = push(back(h), at("A", 1));
    expect(current(h)).toEqual(at("A", 1));
    expect(canGoForward(h)).toBe(true);
  });

  it(`is bounded to ${MAX_HISTORY} entries, dropping the oldest`, () => {
    const h = pushAll(Array.from({ length: MAX_HISTORY + 5 }, (_, i) => at("A", i + 1)));
    expect(h.entries).toHaveLength(MAX_HISTORY);
    expect(h.entries[0].line).toBe(6);
    expect(current(h)?.line).toBe(MAX_HISTORY + 5);
  });

  describe("with the location the user is leaving", () => {
    it("updates the current entry to the line the user moved to in the same file", () => {
      const h = push(pushAll([at("A", 10)]), at("B", 5), at("a", 42));
      expect(lines(h)).toEqual(["A:42", "B:5"]);
    });

    it("records a file reached without a navigation (tab click) before the new one", () => {
      const h = push(pushAll([at("A", 10)]), at("C", 1), at("B", 7));
      expect(lines(h)).toEqual(["A:10", "B:7", "C:1"]);
    });

    it("records where the user was when history is empty (tabs restored)", () => {
      const h = push(EMPTY_HISTORY, at("B", 1), at("A", 30));
      expect(lines(h)).toEqual(["A:30", "B:1"]);
    });

    it("keeps the entry's line when the current line is unknown", () => {
      const h = push(pushAll([at("A", 10)]), at("B"), at("A"));
      expect(lines(h)).toEqual(["A:10", "B:-"]);
    });

    it("merges the departure point and the target when they are the same", () => {
      const h = push(pushAll([at("A", 10)]), at("A", 50), at("A", 50));
      expect(lines(h)).toEqual(["A:50"]);
    });
  });
});

describe("back and forward", () => {
  it("move through the entries without adding any", () => {
    let h = pushAll([at("A", 1), at("B", 2), at("C", 3)]);
    h = back(h);
    expect(current(h)).toEqual(at("B", 2));
    h = back(h);
    expect(current(h)).toEqual(at("A", 1));
    expect(canGoBack(h)).toBe(false);
    h = forward(h);
    expect(current(h)).toEqual(at("B", 2));
    expect(h.entries).toHaveLength(3);
  });

  it("do nothing at either end", () => {
    const h = pushAll([at("A"), at("B")]);
    expect(forward(h)).toBe(h);
    const first = back(h);
    expect(back(first)).toBe(first);
    expect(back(EMPTY_HISTORY)).toBe(EMPTY_HISTORY);
    expect(forward(EMPTY_HISTORY)).toBe(EMPTY_HISTORY);
  });

  it("remember the line the user scrolled to, so the other direction returns there", () => {
    let h = pushAll([at("A", 1), at("B", 2)]);
    h = back(h, at("B", 80));
    expect(current(h)).toEqual(at("A", 1));
    h = forward(h, at("A", 15));
    expect(current(h)).toEqual(at("B", 80));
    h = back(h);
    expect(current(h)).toEqual(at("A", 15));
  });

  it("back from a file reached without a navigation returns to the last entry", () => {
    let h = pushAll([at("X"), at("A", 10)]);
    h = back(h, at("B", 3));
    expect(current(h)).toEqual(at("A", 10));
    expect(lines(h)).toEqual(["X:-", "A:10", "B:3"]);
    expect(current(forward(h))).toEqual(at("B", 3));
  });

  it("forward from a file reached without a navigation does not record it", () => {
    let h = back(pushAll([at("A"), at("B")]));
    h = forward(h, at("C", 4));
    expect(lines(h)).toEqual(["A:-", "B:-"]);
    expect(current(h)).toEqual(at("B"));
  });
});
