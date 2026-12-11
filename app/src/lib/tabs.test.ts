import { describe, expect, it } from "vitest";
import { tabOnBuildEnd, tabOnStart, tabsFor } from "./tabs";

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
