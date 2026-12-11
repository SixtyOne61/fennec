import { describe, expect, it } from "vitest";
import { isProjectFile, opensInViewer, parentsToList, planDrop } from "./drop";

const ROOT = "C:\\Dev\\Game";

describe("opensInViewer", () => {
  it("shows a file under the root", () => {
    expect(opensInViewer(ROOT, "C:\\Dev\\Game\\Source\\Game\\Player.h", true)).toBe(true);
    expect(opensInViewer(ROOT, "c:/dev/game/README.md", true)).toBe(true);
  });

  it("keeps a new window for a folder, a project file or a path outside", () => {
    expect(opensInViewer(ROOT, "C:\\Dev\\Game\\Source", false)).toBe(false);
    expect(opensInViewer(ROOT, "C:\\Dev\\Game\\Game.uproject", true)).toBe(false);
    expect(opensInViewer(ROOT, "C:\\Dev\\Game\\Tools\\Tools.sln", true)).toBe(false);
    expect(opensInViewer(ROOT, "C:\\Dev\\Other\\main.cpp", true)).toBe(false);
    expect(opensInViewer(ROOT, "C:\\Dev\\GameTools\\main.cpp", true)).toBe(false);
    expect(opensInViewer(ROOT, ROOT, false)).toBe(false);
  });

  it("never shows anything without a root", () => {
    expect(opensInViewer(null, "C:\\Dev\\Game\\main.cpp", true)).toBe(false);
  });
});

describe("isProjectFile", () => {
  it("reads the extension, case ignored", () => {
    expect(isProjectFile("C:\\a\\App.CSPROJ")).toBe(true);
    expect(isProjectFile("C:\\a\\x.slnx")).toBe(true);
    expect(isProjectFile("C:\\a\\x.cpp")).toBe(false);
    expect(isProjectFile("C:\\a\\.sln")).toBe(false);
  });
});

describe("planDrop", () => {
  const files = new Set(["C:\\Dev\\Game\\a.cpp", "C:\\Dev\\Game\\b.h", "C:\\Dev\\Game\\Game.uproject", "D:\\x.cpp"]);
  const isFile = (p: string) => files.has(p);

  it("opens several files as several tabs", () => {
    expect(planDrop(ROOT, ["C:\\Dev\\Game\\a.cpp", "C:\\Dev\\Game\\b.h"], isFile)).toEqual({
      files: ["C:\\Dev\\Game\\a.cpp", "C:\\Dev\\Game\\b.h"],
      window: null,
    });
  });

  it("sends the first other path to a new window", () => {
    expect(planDrop(ROOT, ["C:\\Dev\\Game\\Source", "C:\\Dev\\Game\\a.cpp", "D:\\x.cpp"], isFile)).toEqual({
      files: ["C:\\Dev\\Game\\a.cpp"],
      window: "C:\\Dev\\Game\\Source",
    });
    expect(planDrop(ROOT, ["C:\\Dev\\Game\\Game.uproject"], isFile)).toEqual({ files: [], window: "C:\\Dev\\Game\\Game.uproject" });
  });
});

describe("parentsToList", () => {
  it("lists each parent once, relative to the root", () => {
    expect(
      parentsToList(ROOT, ["C:\\Dev\\Game\\a.cpp", "C:\\Dev\\Game\\b.h", "C:\\Dev\\Game\\Source\\Game\\c.h", "D:\\x.cpp", "C:\\Dev\\Game\\Game.uproject"]),
    ).toEqual(["", "Source/Game"]);
  });
});
