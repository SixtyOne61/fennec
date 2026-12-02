import { describe, expect, it } from "vitest";
import { DEFAULT_SPLIT, sanitizeLayout, toSaved } from "./layout";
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
  });

  it("keeps valid values", () => {
    const l = sanitizeLayout(
      { viewerSplit: 40, tab: "problems", hiddenLevels: { editor: ["v", "l"] }, groupProblemsByFile: true },
      unrealTabs,
      "editor",
    );
    expect(l).toEqual({
      viewerSplit: 40,
      tab: "problems",
      hiddenLevels: { build: ["v"], run: ["v"], editor: ["v", "l"] },
      groupProblemsByFile: true,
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
});

describe("toSaved", () => {
  it("round-trips through sanitizeLayout", () => {
    const l = sanitizeLayout({ viewerSplit: 33.33333, tab: "run" }, dotnetTabs, "build");
    const back = sanitizeLayout(toSaved(l), dotnetTabs, "build");
    expect(back.viewerSplit).toBe(33.3);
    expect(back.tab).toBe("run");
  });
});
