import { describe, expect, it } from "vitest";
import {
  AI_PANEL_MIN,
  DEBUG_PANEL_MIN,
  DEFAULT_AI_PANEL_WIDTH,
  DEFAULT_DEBUG_PANEL_WIDTH,
  DEFAULT_SIDEBAR_WIDTH,
  DEFAULT_SPLIT,
  DIVIDER_WIDTH,
  MIDDLE_MIN,
  SIDEBAR_MIN,
  type SideWidths,
  dragMaxWidth,
  sanitizeLayout,
  sideColumnWidths,
  toSaved,
} from "./layout";
import type { Tab } from "./tabs";

const unrealTabs: Tab[] = ["editor", "build", "run", "problems"];
const dotnetTabs: Tab[] = ["build", "run", "problems"];

describe("sanitizeLayout", () => {
  it("gives defaults for a project with no saved layout", () => {
    const l = sanitizeLayout(undefined, unrealTabs, "editor");
    expect(l.viewerSplit).toBe(DEFAULT_SPLIT);
    expect(l.tab).toBe("editor");
    expect(l.hiddenLevels.editor).toEqual(["v"]);
    expect(l.groupProblemsByFile).toBe(false);
    expect(l.sidebarVisible).toBe(true);
    expect(l.sidebarWidth).toBe(DEFAULT_SIDEBAR_WIDTH);
    expect(l.sidebarView).toBe("files");
    expect(l.expandedFolders).toEqual([]);
    expect(l.searchMode).toBe("text");
    expect(l.aiPanelOpen).toBe(false);
    expect(l.aiPanelWidth).toBe(DEFAULT_AI_PANEL_WIDTH);
    expect(l.debugPanelOpen).toBe(true);
    expect(l.debugPanelWidth).toBe(DEFAULT_DEBUG_PANEL_WIDTH);
    expect(l.debugEngineFrames).toBe(true);
    expect(l.bottomCollapsed).toBe(false);
  });

  it("keeps valid values", () => {
    const l = sanitizeLayout(
      {
        viewerSplit: 40,
        bottomCollapsed: true,
        tab: "problems",
        hiddenLevels: { editor: ["v", "l"] },
        groupProblemsByFile: true,
        sidebarVisible: false,
        sidebarWidth: 320,
        sidebarView: "search",
        expandedFolders: ["Source", "Source/Game"],
        searchMode: "semantic",
        aiPanelOpen: true,
        aiPanelWidth: 450,
        debugPanelOpen: false,
        debugPanelWidth: 300,
        debugEngineFrames: false,
      },
      unrealTabs,
      "editor",
    );
    expect(l).toEqual({
      viewerSplit: 40,
      bottomCollapsed: true,
      tab: "problems",
      hiddenLevels: { build: ["v"], run: ["v"], editor: ["v", "l"], debug: ["v"] },
      groupProblemsByFile: true,
      sidebarVisible: false,
      sidebarWidth: 320,
      sidebarView: "search",
      expandedFolders: ["Source", "Source/Game"],
      searchMode: "semantic",
      aiPanelOpen: true,
      aiPanelWidth: 450,
      debugPanelOpen: false,
      debugPanelWidth: 300,
      debugEngineFrames: false,
    });
  });

  it("drops invalid values", () => {
    const l = sanitizeLayout(
      { viewerSplit: 300, tab: "editor", hiddenLevels: { build: ["x", "w", "w"], run: "v" as unknown as string[] } },
      dotnetTabs,
      "build",
    );
    expect(l.viewerSplit).toBe(85);
    expect(l.tab).toBe("build"); // no editor tab outside Unreal
    expect(l.hiddenLevels.build).toEqual(["w"]);
    expect(l.hiddenLevels.run).toEqual(["v"]);
  });

  it("keeps the hidden crash level", () => {
    const l = sanitizeLayout({ hiddenLevels: { build: ["v", "f"], run: ["f", "c"] } }, dotnetTabs, "build");
    expect(l.hiddenLevels.build).toEqual(["v", "f"]);
    expect(l.hiddenLevels.run).toEqual(["f"]);
    expect(l.hiddenLevels.editor).toEqual(["v"]);
  });

  it("drops invalid sidebar values", () => {
    const l = sanitizeLayout(
      { sidebarWidth: 5000, sidebarView: "outline", sidebarVisible: null, expandedFolders: ["../x", "Content/Maps", "Source"] },
      dotnetTabs,
      "build",
    );
    expect(l.sidebarWidth).toBe(800);
    expect(l.sidebarView).toBe("files");
    expect(l.sidebarVisible).toBe(true);
    expect(l.expandedFolders).toEqual(["Source"]);
    expect(sanitizeLayout({ searchMode: "fuzzy" }, dotnetTabs, "build").searchMode).toBe("text");
    expect(sanitizeLayout({ sidebarWidth: Number.NaN }, dotnetTabs, "build").sidebarWidth).toBe(DEFAULT_SIDEBAR_WIDTH);
  });
});

describe("bottomCollapsed", () => {
  it("is expanded for old state files and anything that is not true", () => {
    expect(sanitizeLayout({ viewerSplit: 40 }, dotnetTabs, "build").bottomCollapsed).toBe(false);
    expect(sanitizeLayout({ bottomCollapsed: null }, dotnetTabs, "build").bottomCollapsed).toBe(false);
    expect(sanitizeLayout({ bottomCollapsed: "yes" as unknown as boolean }, dotnetTabs, "build").bottomCollapsed).toBe(false);
    expect(sanitizeLayout({ bottomCollapsed: true }, dotnetTabs, "build").bottomCollapsed).toBe(true);
  });

  it("round-trips through toSaved", () => {
    const l = sanitizeLayout({ bottomCollapsed: true }, dotnetTabs, "build");
    expect(toSaved(l).bottomCollapsed).toBe(true);
    expect(sanitizeLayout(toSaved(l), dotnetTabs, "build").bottomCollapsed).toBe(true);
  });
});

describe("toSaved", () => {
  it("round-trips through sanitizeLayout", () => {
    const l = sanitizeLayout({ viewerSplit: 33.33333, tab: "run" }, dotnetTabs, "build");
    const back = sanitizeLayout(toSaved(l), dotnetTabs, "build");
    expect(back.viewerSplit).toBe(33.3);
    expect(back.tab).toBe("run");
  });

  it("remembers the AI panel width and keeps it in range", () => {
    expect(sanitizeLayout({ aiPanelWidth: 9000 }, dotnetTabs, "build").aiPanelWidth).toBe(800);
    expect(sanitizeLayout({ aiPanelWidth: 10 }, dotnetTabs, "build").aiPanelWidth).toBe(260);
    expect(sanitizeLayout({ aiPanelWidth: Number.NaN }, dotnetTabs, "build").aiPanelWidth).toBe(DEFAULT_AI_PANEL_WIDTH);
    // Only a real `true` opens it.
    expect(sanitizeLayout({ aiPanelOpen: "yes" as unknown as boolean }, dotnetTabs, "build").aiPanelOpen).toBe(false);
    const l = sanitizeLayout({ aiPanelOpen: true, aiPanelWidth: 400.4 }, dotnetTabs, "build");
    const back = sanitizeLayout(toSaved(l), dotnetTabs, "build");
    expect([back.aiPanelOpen, back.aiPanelWidth]).toEqual([true, 400]);
  });

  it("remembers the Debug panel and keeps its width in range", () => {
    expect(sanitizeLayout({ debugPanelWidth: 9000 }, unrealTabs, "editor").debugPanelWidth).toBe(800);
    expect(sanitizeLayout({ debugPanelWidth: 10 }, unrealTabs, "editor").debugPanelWidth).toBe(220);
    // Only a real `false` closes it or hides the engine frames.
    const odd = sanitizeLayout({ debugPanelOpen: "no" as unknown as boolean, debugEngineFrames: null }, unrealTabs, "editor");
    expect([odd.debugPanelOpen, odd.debugEngineFrames]).toEqual([true, true]);
    const l = sanitizeLayout({ debugPanelOpen: false, debugPanelWidth: 333.6, debugEngineFrames: false }, unrealTabs, "editor");
    const back = sanitizeLayout(toSaved(l), unrealTabs, "editor");
    expect([back.debugPanelOpen, back.debugPanelWidth, back.debugEngineFrames]).toEqual([false, 334, false]);
  });

  it("round-trips the sidebar", () => {
    const l = sanitizeLayout(
      { sidebarVisible: false, sidebarWidth: 250.6, sidebarView: "search", expandedFolders: ["Source", "Source/Game"] },
      dotnetTabs,
      "build",
    );
    const back = sanitizeLayout(toSaved(l), dotnetTabs, "build");
    expect(back.sidebarVisible).toBe(false);
    expect(back.sidebarWidth).toBe(251);
    expect(back.sidebarView).toBe("search");
    expect(back.expandedFolders).toEqual(["Source", "Source/Game"]);
    expect(sanitizeLayout(toSaved({ ...l, searchMode: "semantic" }), dotnetTabs, "build").searchMode).toBe("semantic");
  });
});

describe("the Debug console", () => {
  it("has its own level filter and its tab is kept while the module is on", () => {
    const tabs: Tab[] = ["editor", "build", "run", "debug", "problems"];
    const l = sanitizeLayout({ tab: "debug", hiddenLevels: { debug: ["v", "l"] } }, tabs, "editor");
    expect(l.tab).toBe("debug");
    expect(l.hiddenLevels.debug).toEqual(["v", "l"]);
    // Module off: the tab is gone, the default one is shown.
    expect(sanitizeLayout({ tab: "debug" }, unrealTabs, "editor").tab).toBe("editor");
  });
});

describe("sideColumnWidths", () => {
  const defaults: SideWidths = { sidebar: DEFAULT_SIDEBAR_WIDTH, ai: DEFAULT_AI_PANEL_WIDTH, debug: DEFAULT_DEBUG_PANEL_WIDTH };
  /** Every combination of shown columns, from the given widths. */
  function combinations(w: SideWidths): SideWidths[] {
    const out: SideWidths[] = [];
    for (let mask = 0; mask < 8; mask++) {
      out.push({ sidebar: mask & 1 ? w.sidebar : null, ai: mask & 2 ? w.ai : null, debug: mask & 4 ? w.debug : null });
    }
    return out;
  }
  function middle(total: number, w: SideWidths): number {
    return Object.values(w).reduce<number>((n, c) => n - (c === null ? 0 : c + DIVIDER_WIDTH), total);
  }

  it("keeps the saved widths when they fit", () => {
    for (const total of [1280, 1600, 1920]) {
      for (const saved of combinations(defaults)) {
        // All three at 1280 px is the one that does not fit (below).
        if (total === 1280 && saved.sidebar && saved.ai && saved.debug) continue;
        expect(sideColumnWidths(total, saved)).toEqual(saved);
      }
    }
  });

  it("shrinks the AI panel first so the code keeps 320 px", () => {
    // 280 + 380 + 340 + 15 = 1015: 55 px too many at 1280.
    const shown = sideColumnWidths(1280, defaults);
    expect(shown).toEqual({ sidebar: 280, ai: 325, debug: 340 });
    expect(middle(1280, shown)).toBe(MIDDLE_MIN);
  });

  it("leaves the middle column its minimum with oversize saved widths, the sidebar last", () => {
    const big: SideWidths = { sidebar: 800, ai: 800, debug: 800 };
    for (const total of [1280, 1600, 1920]) {
      for (const saved of combinations(big)) {
        const shown = sideColumnWidths(total, saved);
        expect(middle(total, shown)).toBeGreaterThanOrEqual(MIDDLE_MIN);
        for (const c of ["sidebar", "ai", "debug"] as const) {
          expect(shown[c] === null).toBe(saved[c] === null);
          if (shown[c] !== null) expect(shown[c]).toBeLessThanOrEqual(saved[c]!);
        }
      }
    }
    expect(sideColumnWidths(1600, big)).toEqual({ sidebar: 785, ai: AI_PANEL_MIN, debug: DEBUG_PANEL_MIN });
    expect(sideColumnWidths(1920, big)).toEqual({ sidebar: 800, ai: AI_PANEL_MIN, debug: 525 });
  });

  it("shrinks to the minimums, then leaves the sidebar out", () => {
    // Fits at 1000 px once the right panels are at their minimum.
    expect(sideColumnWidths(1000, defaults)).toEqual({ sidebar: 185, ai: AI_PANEL_MIN, debug: DEBUG_PANEL_MIN });
    // 160 + 260 + 220 + 15 + 320 = 975: below that the sidebar goes.
    expect(sideColumnWidths(975, defaults)).toEqual({ sidebar: SIDEBAR_MIN, ai: AI_PANEL_MIN, debug: DEBUG_PANEL_MIN });
    expect(sideColumnWidths(974, defaults)).toEqual({ sidebar: null, ai: 304, debug: 340 });
    // The right panels take back what the sidebar frees.
    expect(sideColumnWidths(700, { sidebar: 280, ai: 380, debug: null })).toEqual({ sidebar: null, ai: 375, debug: null });
    // Too narrow even without it: the right panels stay at their minimum.
    expect(sideColumnWidths(720, defaults)).toEqual({ sidebar: null, ai: AI_PANEL_MIN, debug: DEBUG_PANEL_MIN });
  });

  it("does not change the saved widths", () => {
    const saved = { ...defaults };
    sideColumnWidths(720, saved);
    expect(saved).toEqual(defaults);
  });
});

describe("dragMaxWidth", () => {
  it("leaves the middle column its minimum next to the other shown columns", () => {
    const shown: SideWidths = { sidebar: 280, ai: 325, debug: 340 };
    expect(dragMaxWidth(1280, shown, "ai")).toBe(325);
    expect(dragMaxWidth(1280, shown, "sidebar")).toBe(280);
    expect(dragMaxWidth(1600, shown, "debug")).toBe(1600 - MIDDLE_MIN - 285 - 330 - DIVIDER_WIDTH);
    expect(dragMaxWidth(1280, { sidebar: 280, ai: null, debug: null }, "sidebar")).toBe(1280 - MIDDLE_MIN - DIVIDER_WIDTH);
  });

  it("never goes below the column's own minimum", () => {
    expect(dragMaxWidth(720, { sidebar: null, ai: 260, debug: 220 }, "debug")).toBe(DEBUG_PANEL_MIN);
  });
});
