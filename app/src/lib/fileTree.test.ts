import { describe, expect, it } from "vitest";
import {
  FileTree,
  ancestors,
  isBinaryName,
  joinPath,
  parentOf,
  relativeTo,
  sanitizeExpandedFolders,
  toAbsolute,
  type TreeEntry,
} from "./fileTree";

const dir = (name: string, excluded = false): TreeEntry => ({ name, isDir: true, excluded, cloudOnly: false });
const file = (name: string, cloudOnly = false): TreeEntry => ({ name, isDir: false, excluded: false, cloudOnly });

function loaded(): FileTree {
  const t = new FileTree();
  t.setListing("", [dir("Content"), dir("Saved", true), dir("Source"), file("Game.uproject")]);
  return t;
}

describe("paths", () => {
  it("joins, splits and lists ancestors", () => {
    expect(joinPath("", "Source")).toBe("Source");
    expect(joinPath("Source", "Game")).toBe("Source/Game");
    expect(parentOf("Source/Game/A.h")).toBe("Source/Game");
    expect(parentOf("Source")).toBe("");
    expect(ancestors("Source/Game/A.h")).toEqual(["Source", "Source/Game"]);
    expect(ancestors("A.h")).toEqual([]);
  });

  it("converts between absolute and relative paths, ignoring case and slashes", () => {
    expect(relativeTo("C:\\Projects\\Game", "c:/projects/game/Source/A.h")).toBe("Source/A.h");
    expect(relativeTo("C:\\Projects\\Game\\", "C:\\Projects\\Game\\Source\\A.h")).toBe("Source/A.h");
    expect(relativeTo("C:\\Projects\\Game", "C:\\Projects\\GameOther\\A.h")).toBeNull();
    expect(relativeTo("C:\\Projects\\Game", "C:\\Projects\\Game")).toBeNull();
    expect(toAbsolute("C:\\Projects\\Game", "Source/A.h")).toBe("C:\\Projects\\Game\\Source\\A.h");
    expect(toAbsolute("C:\\Projects\\Game\\", "")).toBe("C:\\Projects\\Game");
    // An engine header comes absolute: kept, with backslashes.
    expect(toAbsolute("C:\\Projects\\Game", "D:/UE/Engine/Source/Core.h")).toBe("D:\\UE\\Engine\\Source\\Core.h");
    expect(toAbsolute("C:\\Projects\\Game", "\\\\server\\share\\A.h")).toBe("\\\\server\\share\\A.h");
  });

  it("recognizes binary files by extension", () => {
    expect(isBinaryName("BP_Hero.uasset")).toBe(true);
    expect(isBinaryName("Map.UMAP")).toBe(true);
    expect(isBinaryName("icon.png")).toBe(true);
    expect(isBinaryName("Hero.cpp")).toBe(false);
    expect(isBinaryName("README")).toBe(false);
    expect(isBinaryName(".gitignore")).toBe(false);
  });
});

describe("FileTree", () => {
  it("shows the root listing, folders collapsed", () => {
    const rows = loaded().rows();
    expect(rows.map((r) => [r.path, r.depth, r.expanded])).toEqual([
      ["Content", 0, false],
      ["Saved", 0, false],
      ["Source", 0, false],
      ["Game.uproject", 0, false],
    ]);
    expect(rows[1].excluded).toBe(true);
  });

  it("expands lazily: a folder is loading until its listing arrives", () => {
    const t = loaded();
    expect(t.expand("Source")).toBe(true);
    expect(t.rows().find((r) => r.path === "Source")).toMatchObject({ expanded: true, loading: true });
    t.setListing("Source", [dir("Game"), file("Game.Target.cs")]);
    expect(t.rows().map((r) => r.path)).toEqual([
      "Content",
      "Saved",
      "Source",
      "Source/Game",
      "Source/Game.Target.cs",
      "Game.uproject",
    ]);
    expect(t.rows()[3].depth).toBe(1);
    // Already listed: nothing to load.
    expect(t.expand("Source")).toBe(false);
  });

  it("collapsing forgets the folder and everything below it", () => {
    const t = loaded();
    t.expand("Source");
    t.setListing("Source", [dir("Game")]);
    t.expand("Source/Game");
    t.setListing("Source/Game", [file("A.h")]);
    t.collapse("Source");
    expect(t.expandedList()).toEqual([]);
    expect(t.isListed("Source/Game")).toBe(false);
    expect(t.rows()).toHaveLength(4);
  });

  it("ignores a listing for a folder collapsed meanwhile", () => {
    const t = loaded();
    t.expand("Source");
    t.collapse("Source");
    t.setListing("Source", [file("A.h")]);
    expect(t.rows()).toHaveLength(4);
  });

  it("a new listing drops expanded subfolders that are gone", () => {
    const t = loaded();
    t.expand("Source");
    t.setListing("Source", [dir("Game"), dir("Old")]);
    t.expand("Source/Old");
    t.setListing("Source/Old", [file("x.h")]);
    t.setListing("Source", [dir("Game")]);
    expect(t.expandedList()).toEqual(["Source"]);
  });

  it("a failed listing collapses the folder", () => {
    const t = loaded();
    t.expand("Source");
    t.listingFailed("Source");
    expect(t.expandedList()).toEqual([]);
  });

  it("restores expanded folders and lists parents first", () => {
    const t = new FileTree();
    t.restore(["Source/Game", "Source"]);
    expect(t.foldersToList()).toEqual(["", "Source", "Source/Game"]);
    expect(t.expandedList()).toEqual(["Source", "Source/Game"]);
  });

  it("changes re-list the listed parent folders only", () => {
    const t = loaded();
    t.expand("Source");
    t.setListing("Source", [dir("Game")]);
    const dirs = t.applyChanges([
      { path: "Source/New.h", kind: "created" },
      { path: "Source/Game/A.h", kind: "modified" }, // Source/Game is not expanded
      { path: "Readme.md", kind: "created" },
      { path: "Source/Other.h", kind: "removed" },
    ]);
    expect(dirs.sort()).toEqual(["", "Source"]);
  });

  it("a removed expanded folder is collapsed and its parent re-listed", () => {
    const t = loaded();
    t.expand("Source");
    t.setListing("Source", [dir("Game")]);
    t.expand("Source/Game");
    t.setListing("Source/Game", [file("A.h")]);
    const dirs = t.applyChanges([{ path: "Source/Game", kind: "removed" }]);
    expect(dirs).toEqual(["Source"]);
    expect(t.expandedList()).toEqual(["Source"]);
  });

  it("a modified expanded folder is re-listed itself", () => {
    const t = loaded();
    t.expand("Source");
    t.setListing("Source", []);
    expect(t.applyChanges([{ path: "Source", kind: "modified" }]).sort()).toEqual(["", "Source"]);
  });

  it("finds a child by name ignoring case", () => {
    const t = loaded();
    expect(t.child("", "source")?.name).toBe("Source");
    expect(t.child("", "nope")).toBeUndefined();
    expect(t.child("Content", "x")).toBeUndefined();
  });
});

describe("sanitizeExpandedFolders", () => {
  it("keeps valid relative folders whose parents are expanded", () => {
    expect(
      sanitizeExpandedFolders([
        "Source",
        "Source/Game",
        "Source/Game",
        "Content/Maps", // parent not expanded
        "../Up",
        "C:/Abs",
        "/Abs",
        "a\\b",
        "",
        42,
        "Source//X",
      ]),
    ).toEqual(["Source", "Source/Game"]);
    expect(sanitizeExpandedFolders(undefined)).toEqual([]);
    expect(sanitizeExpandedFolders("Source")).toEqual([]);
  });
});
