import { describe, expect, it } from "vitest";
import { paletteItems, pushRecent } from "./palette";

const cmds = [
  { id: "build", label: "Build", enabled: true },
  { id: "debug", label: "Debug", enabled: false },
  { id: "rebuild", label: "Rebuild", enabled: true },
  { id: "debug_attach", label: "Attach to process", enabled: false },
  { id: "command_palette", label: "Command palette", enabled: true },
  { id: "settings", label: "Settings", enabled: true },
];
const ids = (xs: { id: string }[]) => xs.map((x) => x.id);

describe("palette", () => {
  it("lists disabled commands after the enabled ones that match", () => {
    expect(ids(paletteItems(cmds, "b", []))).toEqual(["build", "rebuild", "debug"]);
    expect(ids(paletteItems(cmds, "deb", []))).toEqual(["debug"]);
  });

  it("never lists the palette itself", () => {
    expect(ids(paletteItems(cmds, "", []))).not.toContain("command_palette");
    expect(ids(paletteItems(cmds, "palette", []))).toEqual([]);
  });

  it("shows the recent commands first when the query is empty", () => {
    expect(ids(paletteItems(cmds, "", ["settings", "debug", "gone"]))).toEqual([
      "settings",
      "debug",
      "build",
      "rebuild",
      "debug_attach",
    ]);
  });

  it("ignores the recent list while a query is typed", () => {
    expect(ids(paletteItems(cmds, "build", ["rebuild"]))).toEqual(["build", "rebuild"]);
  });

  it("keeps the last five commands run, most recent first, once each", () => {
    let r: string[] = [];
    for (const id of ["a", "b", "c", "a", "d", "e", "f"]) r = pushRecent(r, id);
    expect(r).toEqual(["f", "e", "d", "a", "c"]);
    expect(pushRecent(r, "command_palette")).toEqual(r);
  });
});
