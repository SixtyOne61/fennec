import { describe, expect, it } from "vitest";
import {
  EMPTY_TABS,
  MAX_TABS,
  activeTab,
  activateTab,
  closeAllTabs,
  closeOtherTabs,
  closeTab,
  closeTabsToRight,
  openTab,
  previousTab,
  restoreTabs,
  setScroll,
  togglePin,
  toSavedTabs,
  type ViewerTabs,
} from "./viewerTabs";

function openAll(paths: string[], s: ViewerTabs = EMPTY_TABS): ViewerTabs {
  return paths.reduce((acc, p) => openTab(acc, p, null), s);
}

const paths = (s: ViewerTabs) => s.tabs.map((t) => t.path);

describe("openTab", () => {
  it("adds a tab and makes it active", () => {
    const s = openTab(EMPTY_TABS, "C:/p/A.cpp", 12, 3);
    expect(paths(s)).toEqual(["C:/p/A.cpp"]);
    expect(s.active).toBe("C:/p/A.cpp");
    expect(activeTab(s)).toMatchObject({ line: 12, column: 3, pinned: false });
  });

  it("switches to a file already open instead of duplicating it", () => {
    let s = openAll(["C:/p/A.cpp", "C:/p/B.cpp"]);
    s = openTab(s, "C:/p/A.cpp", 40);
    expect(paths(s)).toEqual(["C:/p/A.cpp", "C:/p/B.cpp"]);
    expect(s.active).toBe("C:/p/A.cpp");
    expect(activeTab(s)?.line).toBe(40);
  });

  it("matches paths case-insensitively and across slash styles (Windows)", () => {
    let s = openAll(["C:/p/Source/A.cpp"]);
    s = openTab(s, "c:\\P\\source\\a.cpp", 5);
    expect(s.tabs).toHaveLength(1);
    expect(activeTab(s)?.line).toBe(5);
  });

  it("keeps the line of an open tab when opened without one", () => {
    let s = openTab(EMPTY_TABS, "A", 10);
    s = openTab(s, "B", null);
    s = openTab(s, "A", null);
    expect(activeTab(s)?.line).toBe(10);
  });

  it("closes the least recently used tab beyond the maximum", () => {
    const names = Array.from({ length: MAX_TABS }, (_, i) => `F${i}`);
    let s = openAll(names);
    s = activateTab(s, "F0"); // F0 used again: F1 is now the oldest
    s = openTab(s, "NEW", null);
    expect(s.tabs).toHaveLength(MAX_TABS);
    expect(paths(s)).not.toContain("F1");
    expect(paths(s)).toContain("F0");
    expect(s.active).toBe("NEW");
  });

  it("never closes pinned tabs to make room", () => {
    const names = Array.from({ length: MAX_TABS }, (_, i) => `F${i}`);
    let s = openAll(names);
    s = togglePin(s, "F0");
    s = togglePin(s, "F1");
    s = openTab(s, "NEW", null);
    expect(paths(s)).toContain("F0");
    expect(paths(s)).toContain("F1");
    expect(paths(s)).not.toContain("F2");
  });

  it("goes over the maximum only when every other tab is pinned", () => {
    let s = openAll(Array.from({ length: MAX_TABS }, (_, i) => `F${i}`));
    for (const t of s.tabs) s = togglePin(s, t.path);
    s = openTab(s, "NEW", null);
    expect(s.tabs).toHaveLength(MAX_TABS + 1);
    expect(s.active).toBe("NEW");
  });
});

describe("MRU order", () => {
  it("previousTab goes to the tab used before the active one", () => {
    let s = openAll(["A", "B", "C"]);
    s = activateTab(s, "A");
    expect(previousTab(s).active).toBe("C");
    // Twice in a row toggles between the two most recent tabs.
    expect(previousTab(previousTab(s)).active).toBe("A");
  });

  it("previousTab does nothing with one tab or none", () => {
    expect(previousTab(EMPTY_TABS)).toEqual(EMPTY_TABS);
    const one = openAll(["A"]);
    expect(previousTab(one).active).toBe("A");
  });

  it("closing the active tab activates the most recently used one", () => {
    let s = openAll(["A", "B", "C"]);
    s = activateTab(s, "A");
    s = closeTab(s, "A");
    expect(s.active).toBe("C");
    s = closeTab(s, "C");
    expect(s.active).toBe("B");
    s = closeTab(s, "B");
    expect(s.active).toBeNull();
    expect(s.tabs).toEqual([]);
  });

  it("closing an inactive tab keeps the active one", () => {
    let s = openAll(["A", "B", "C"]);
    s = closeTab(s, "A");
    expect(s.active).toBe("C");
    expect(paths(s)).toEqual(["B", "C"]);
    expect(s.mru).toEqual(["C", "B"]);
  });
});

describe("closing several tabs", () => {
  it("close others keeps the clicked tab and the pinned ones, and activates the clicked tab", () => {
    let s = openAll(["A", "B", "C", "D"]);
    s = togglePin(s, "D");
    s = closeOtherTabs(s, "B");
    expect(paths(s)).toEqual(["D", "B"]);
    expect(s.active).toBe("B");
    expect(s.mru).toEqual(["B", "D"]);
  });

  it("close to the right keeps the active tab when it is on the left", () => {
    let s = openAll(["A", "B", "C", "D"]);
    s = activateTab(s, "A");
    s = closeTabsToRight(s, "B");
    expect(paths(s)).toEqual(["A", "B"]);
    expect(s.active).toBe("A");
  });

  it("close to the right activates the clicked tab when the active one is closed", () => {
    let s = openAll(["A", "B", "C", "D"]);
    s = closeTabsToRight(s, "b");
    expect(paths(s)).toEqual(["A", "B"]);
    expect(s.active).toBe("B");
  });

  it("close all keeps only the pinned tabs", () => {
    let s = openAll(["A", "B", "C"]);
    s = togglePin(s, "A");
    s = closeAllTabs(s);
    expect(paths(s)).toEqual(["A"]);
    expect(s.active).toBe("A");
    expect(closeAllTabs(openAll(["A", "B"]))).toEqual({ tabs: [], active: null, mru: [] });
  });

  it("unknown paths change nothing", () => {
    const s = openAll(["A", "B"]);
    expect(closeOtherTabs(s, "Z")).toBe(s);
    expect(closeTabsToRight(s, "Z")).toBe(s);
  });
});

describe("pins", () => {
  it("puts pinned tabs first, in pin order, and unpins in place", () => {
    let s = openAll(["A", "B", "C"]);
    s = togglePin(s, "C");
    s = togglePin(s, "B");
    expect(paths(s)).toEqual(["C", "B", "A"]);
    expect(s.tabs.map((t) => t.pinned)).toEqual([true, true, false]);
    s = togglePin(s, "C");
    expect(paths(s)).toEqual(["B", "C", "A"]);
  });
});

describe("scroll", () => {
  it("is kept per tab", () => {
    let s = openAll(["A", "B"]);
    s = setScroll(s, "A", 420);
    expect(s.tabs.find((t) => t.path === "A")?.scroll).toBe(420);
    expect(setScroll(s, "missing", 1)).toBe(s);
  });
});

describe("restoreTabs / toSavedTabs", () => {
  it("round-trips tabs, pins and the active tab", () => {
    let s = openAll(["A", "B", "C"]);
    s = openTab(s, "B", 7);
    s = togglePin(s, "C");
    const saved = toSavedTabs(s);
    expect(saved).toEqual({
      viewerTabs: [
        { path: "C", line: null, pinned: true },
        { path: "A", line: null, pinned: false },
        { path: "B", line: 7, pinned: false },
      ],
      activeViewerTab: "B",
    });
    const back = restoreTabs(saved.viewerTabs, saved.activeViewerTab);
    expect(back.tabs.map(({ path, line, pinned }) => ({ path, line, pinned }))).toEqual(saved.viewerTabs);
    expect(back.active).toBe("B");
    expect(back.mru[0]).toBe("B");
  });

  it("gives no tabs for missing or old state", () => {
    expect(restoreTabs(undefined, undefined)).toEqual(EMPTY_TABS);
    expect(restoreTabs(null, null)).toEqual(EMPTY_TABS);
    expect(restoreTabs("nope" as unknown, 3 as unknown)).toEqual(EMPTY_TABS);
  });

  it("drops invalid entries and duplicates, fixes bad values", () => {
    const s = restoreTabs(
      [
        { path: "A", line: 3, pinned: false },
        { path: "a", line: 9, pinned: true },
        { path: "", line: 1 },
        { line: 4 },
        null,
        "B",
        { path: "B", line: -2, pinned: "yes" },
        { path: "C", line: 2.5 },
      ],
      "Z",
    );
    expect(s.tabs.map(({ path, line, pinned }) => ({ path, line, pinned }))).toEqual([
      { path: "A", line: 3, pinned: false },
      { path: "B", line: null, pinned: false },
      { path: "C", line: null, pinned: false },
    ]);
    // Unknown active tab: the first one.
    expect(s.active).toBe("A");
  });

  it("puts pinned tabs first and keeps at most the maximum, pinned ones kept", () => {
    const many = Array.from({ length: MAX_TABS + 5 }, (_, i) => ({ path: `F${i}`, line: null, pinned: i === MAX_TABS + 4 }));
    const s = restoreTabs(many, `F${MAX_TABS + 4}`);
    expect(s.tabs).toHaveLength(MAX_TABS);
    expect(s.tabs[0]).toMatchObject({ path: `F${MAX_TABS + 4}`, pinned: true });
    expect(s.active).toBe(`F${MAX_TABS + 4}`);
  });
});
