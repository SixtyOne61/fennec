import { describe, expect, it } from "vitest";
import { DEFAULT_SIDEBAR_WIDTH, DEFAULT_SPLIT, sanitizeLayout, toSaved } from "./layout";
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
      },
      unrealTabs,
      "editor",
    );
    expect(l).toEqual({
      viewerSplit: 40,
      tab: "problems",
      hiddenLevels: { build: ["v"], run: ["v"], editor: ["v", "l"] },
      groupProblemsByFile: true,
      sidebarVisible: false,
      sidebarWidth: 320,
      sidebarView: "search",
      expandedFolders: ["Source", "Source/Game"],
      searchMode: "semantic",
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
