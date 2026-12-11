import { describe, expect, it } from "vitest";
import { autoSwitch, tabOnBuildEnd, tabOnStart, tabsFor, toggleProblemsTab } from "./tabs";

describe("tabOnStart", () => {
  it("switches from a console tab", () => {
    expect(tabOnStart("editor", "build", 3)).toBe("build");
    expect(tabOnStart("build", "editor", 3)).toBe("editor");
  });

  it("stays on Problems when there is something to read", () => {
    expect(tabOnStart("problems", "build", 3)).toBeNull();
  });

  it("leaves an empty Problems panel", () => {
    expect(tabOnStart("problems", "build", 0)).toBe("build");
  });
});

describe("tabOnBuildEnd", () => {
  it("shows Problems after a failed build", () => {
    expect(tabOnBuildEnd("build", "build", true)).toBe("problems");
  });

  it("does nothing after a successful build", () => {
    expect(tabOnBuildEnd("build", "build", false)).toBeNull();
  });

  it("respects a tab the user picked during the build", () => {
    expect(tabOnBuildEnd("editor", "build", true)).toBeNull();
    // Stayed on Problems from the start (no switch): Problems already shown.
    expect(tabOnBuildEnd("problems", "problems", true)).toBe("problems");
  });
});

describe("tabsFor", () => {
  it("shows the Debug console for Unreal projects while the module is on", () => {
    expect(tabsFor("unreal", true)).toEqual(["editor", "build", "run", "debug", "problems"]);
    expect(tabsFor("unreal", false)).not.toContain("debug");
    expect(tabsFor("dotnet", true)).not.toContain("debug");
    expect(tabsFor(undefined, true)).not.toContain("debug");
  });

  it("a debug session starting switches from a console tab like a process", () => {
    expect(tabOnStart("editor", "debug", 3)).toBe("debug");
    expect(tabOnStart("problems", "debug", 3)).toBeNull();
  });
});

describe("toggleProblemsTab", () => {
  const unreal = ["editor", "build", "run", "problems"] as const;

  it("shows Problems from any other tab", () => {
    expect(toggleProblemsTab("build", null, unreal)).toBe("problems");
    expect(toggleProblemsTab("editor", "run", unreal)).toBe("problems");
  });

  it("goes back to the tab shown before Problems", () => {
    expect(toggleProblemsTab("problems", "run", unreal)).toBe("run");
    expect(toggleProblemsTab("problems", "editor", unreal)).toBe("editor");
  });

  it("falls back to the first other tab when the previous one is unknown or gone", () => {
    expect(toggleProblemsTab("problems", null, unreal)).toBe("editor");
    expect(toggleProblemsTab("problems", "debug", unreal)).toBe("editor");
    expect(toggleProblemsTab("problems", "editor", ["build", "run", "problems"])).toBe("build");
  });
});

describe("autoSwitch", () => {
  it("opens a collapsed panel when a process start switches tab", () => {
    const next = tabOnStart("editor", "build", 0);
    expect(autoSwitch("editor", next, true)).toEqual({ tab: "build", collapsed: false });
  });

  it("leaves a collapsed panel collapsed when the tab does not change", () => {
    expect(autoSwitch("build", tabOnStart("build", "build", 0), true)).toEqual({ tab: "build", collapsed: true });
    // Problems with problems stays: no switch, no opening.
    expect(autoSwitch("problems", tabOnStart("problems", "run", 3), true)).toEqual({ tab: "problems", collapsed: true });
  });

  it("opens it when a failed build shows Problems", () => {
    expect(autoSwitch("build", tabOnBuildEnd("build", "build", true), true)).toEqual({ tab: "problems", collapsed: false });
    expect(autoSwitch("build", tabOnBuildEnd("build", "build", false), true)).toEqual({ tab: "build", collapsed: true });
  });

  it("keeps an expanded panel expanded", () => {
    expect(autoSwitch("run", "build", false)).toEqual({ tab: "build", collapsed: false });
    expect(autoSwitch("run", null, false)).toEqual({ tab: "run", collapsed: false });
  });
});
