import { SearchQuery, search, setSearchQuery } from "@codemirror/search";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { currentIndex, firstFrom, matchesOf, stepFrom } from "./findMatches";

const m = [
  { from: 2, to: 5 },
  { from: 10, to: 13 },
  { from: 20, to: 23 },
];

function stateWith(doc: string, q: string) {
  const s = EditorState.create({ doc, extensions: [search()] });
  return s.update({ effects: setSearchQuery.of(new SearchQuery({ search: q })) }).state;
}

describe("matchesOf", () => {
  it("lists the matches in order", () => {
    expect(matchesOf(stateWith("foo bar foo", "foo"))).toEqual([{ from: 0, to: 3 }, { from: 8, to: 11 }]);
  });
  it("is empty without a query or with an invalid regexp", () => {
    expect(matchesOf(stateWith("foo", ""))).toEqual([]);
    const s = EditorState.create({ doc: "foo", extensions: [search()] });
    const bad = s.update({ effects: setSearchQuery.of(new SearchQuery({ search: "(", regexp: true })) }).state;
    expect(matchesOf(bad)).toEqual([]);
  });
});

describe("currentIndex", () => {
  it("finds the match that is the selection", () => {
    expect(currentIndex(m, 10, 13)).toBe(1);
    expect(currentIndex(m, 10, 12)).toBe(-1);
    expect(currentIndex([], 0, 0)).toBe(-1);
  });
});

describe("firstFrom", () => {
  it("takes the first match at or after the position, wrapping", () => {
    expect(firstFrom(m, 0)).toBe(0);
    expect(firstFrom(m, 10)).toBe(1);
    expect(firstFrom(m, 21)).toBe(0);
    expect(firstFrom([], 0)).toBe(-1);
  });
});

describe("stepFrom", () => {
  it("steps from the current match, wrapping", () => {
    expect(stepFrom(m, 20, 23, 1)).toBe(0);
    expect(stepFrom(m, 2, 5, -1)).toBe(2);
  });
  it("steps from a cursor between matches", () => {
    expect(stepFrom(m, 7, 7, 1)).toBe(1);
    expect(stepFrom(m, 7, 7, -1)).toBe(0);
    expect(stepFrom(m, 0, 0, -1)).toBe(2);
  });
});
