import { describe, expect, it } from "vitest";
import { DEFAULT_AI_PANEL_WIDTH, DEFAULT_DEBUG_PANEL_WIDTH, DEFAULT_SIDEBAR_WIDTH, DEFAULT_SPLIT, sanitizeLayout, toSaved } from "./layout";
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
  });

  it("keeps valid values", () => {
    const l = sanitizeLayout(
      {
        viewerSplit: 40,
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
