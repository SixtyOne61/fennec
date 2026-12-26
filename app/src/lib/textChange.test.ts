import { describe, expect, it } from "vitest";
import { textChange, unixLines } from "./textChange";

function apply(before: string, after: string): string {
  const c = textChange(before, after);
  return c ? before.slice(0, c.from) + c.insert + before.slice(c.to) : before;
}

describe("textChange", () => {
  it("is null for the same text", () => expect(textChange("a\nb", "a\nb")).toBeNull());

  it("covers only what changed", () => {
    expect(textChange("a\nb\nc", "a\nX\nc")).toEqual({ from: 2, to: 3, insert: "X" });
    expect(textChange("a\nc", "a\nb\nc")).toEqual({ from: 2, to: 2, insert: "b\n" });
  });

  it("gives the new text back, repeated characters included", () => {
    for (const [a, b] of [["aaa", "aa"], ["aa", "aaaa"], ["", "x"], ["x", ""], ["abab", "ab"], ["ab", "ba"]]) {
      expect(apply(a, b)).toBe(b);
    }
  });

  it("counts Windows line ends as one character", () => expect(unixLines("a\r\nb\rc\n")).toBe("a\nb\nc\n"));
});
