import { describe, expect, it } from "vitest";
import { statusModes, type StatusItem } from "./statusBar";

const items: StatusItem[] = [
  { id: "editor", full: 200, icon: 20 },
  { id: "update", full: 100, icon: 20 },
  { id: "index", full: 150, icon: 20 },
  { id: "engine", full: 150, icon: 20 },
  { id: "semantic", full: 120, icon: 20 },
  { id: "ai", full: 120, icon: 20 },
];
const full = 840;

describe("statusModes", () => {
  it("keeps everything in full when it fits", () => {
    const m = statusModes(1000, 100, items);
    expect(Object.values(m).every((x) => x === "full")).toBe(true);
  });

  it("collapses the lowest priorities first: update, then engine index, then project index", () => {
    expect(statusModes(100 + full - 80, 100, items)).toMatchObject({ update: "icon", engine: "full", editor: "full" });
    expect(statusModes(100 + full - 100, 100, items)).toMatchObject({ update: "icon", engine: "icon", index: "full" });
    expect(statusModes(100 + full - 300, 100, items)).toMatchObject({ update: "icon", engine: "icon", index: "icon", semantic: "full" });
  });

  it("turns every item into an icon before hiding any, the editor connection last", () => {
    const m = statusModes(100 + 6 * 20, 100, items);
    expect(Object.values(m).every((x) => x === "icon")).toBe(true);
    expect(statusModes(100 + 6 * 20 - 1, 100, items)).toMatchObject({ update: "hidden", engine: "icon", editor: "icon" });
  });

  it("hides in priority order, the editor connection last", () => {
    expect(statusModes(100 + 20, 100, items)).toEqual({
      update: "hidden",
      engine: "hidden",
      index: "hidden",
      semantic: "hidden",
      ai: "hidden",
      editor: "icon",
    });
    expect(statusModes(50, 100, items).editor).toBe("hidden");
  });

  it("knows only the items present", () => {
    expect(statusModes(10, 0, [{ id: "ai", full: 50, icon: 5 }])).toEqual({ ai: "icon" });
    expect(statusModes(10, 0, [])).toEqual({});
  });
});
