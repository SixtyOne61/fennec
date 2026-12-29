import { describe, expect, it } from "vitest";
import {
  childKey,
  emptyLocals,
  localsRows,
  toRestore,
  unavailableKey,
  variableAt,
  withLoading,
  withPage,
  type LocalsState,
} from "./debugLocals";
import type { DebugVariable, DebugVariables } from "./ipc";
import { en } from "../locales/en";

const v = (name: string, value = "1", reference = 0): DebugVariable => ({
  name,
  value,
  typeName: "int",
  reference,
  unavailable: null,
});

const page = (stop: number, reference: number, start: number, variables: DebugVariable[], more = false): DebugVariables => ({
  stop,
  reference,
  start,
  variables,
  more,
});

/** The locals of stop 3, frame 0: `count`, `items` (250 items), `self`. */
function frame(): LocalsState {
  return withPage(emptyLocals(3, 0), "", page(3, 1, 0, [v("count", "40"), v("items", "Num=250", 2), v("self", "0x1 {Bastion}", 3)]));
}

describe("locals", () => {
  it("starts loading the frame's locals, then shows them", () => {
    const s = emptyLocals(3, 0);
    expect(localsRows(s, new Set())).toEqual([{ kind: "loading", key: "", depth: 0 }]);
    const rows = localsRows(frame(), new Set());
    expect(rows.map((r) => (r.kind === "variable" ? r.variable.name : r.kind))).toEqual(["count", "items", "self"]);
    expect(rows.every((r) => r.kind === "variable" && !r.expanded)).toBe(true);
  });

  it("shows the children of an expanded value under it, by pages", () => {
    const expanded = new Set(["items"]);
    let s = withLoading(frame(), "items", true);
    let rows = localsRows(s, expanded);
    expect(rows[1]).toMatchObject({ kind: "variable", key: "items", expanded: true });
    expect(rows[2]).toEqual({ kind: "loading", key: "items", depth: 1 });

    const first = Array.from({ length: 100 }, (_, i) => v(`[${i}]`, String(i)));
    s = withPage(s, "items", page(3, 2, 0, first, true));
    rows = localsRows(s, expanded);
    expect(rows).toHaveLength(3 + 100 + 1);
    expect(rows[2]).toMatchObject({ kind: "variable", key: childKey("items", "[0]"), depth: 1 });
    expect(rows[102]).toEqual({ kind: "more", key: "items", depth: 1, shown: 100 });
    expect(rows[103]).toMatchObject({ kind: "variable", key: "self", depth: 0 });

    // The next page follows the ones read.
    const second = Array.from({ length: 50 }, (_, i) => v(`[${100 + i}]`, String(100 + i)));
    s = withPage(s, "items", page(3, 2, 100, second));
    expect(s.children.items.variables).toHaveLength(150);
    expect(s.children.items.more).toBe(false);
    expect(localsRows(s, expanded).some((r) => r.kind === "more")).toBe(false);
    // A page read twice, or one that does not follow, is dropped.
    expect(withPage(s, "items", page(3, 2, 100, second))).toBe(s);
    expect(withPage(s, "items", page(3, 2, 300, second))).toBe(s);
  });

  it("drops the pages of another stop", () => {
    const s = frame();
    expect(withPage(s, "items", page(4, 2, 0, [v("[0]")]))).toBe(s);
  });

  it("hides the children of a collapsed value but keeps them", () => {
    let s = withPage(frame(), "items", page(3, 2, 0, [v("[0]")]));
    expect(localsRows(s, new Set())).toHaveLength(3);
    expect(localsRows(s, new Set(["items"]))).toHaveLength(4);
    // A value without children never expands.
    s = frame();
    expect(localsRows(s, new Set(["count"]))[0]).toMatchObject({ kind: "variable", expanded: false });
  });

  it("finds a variable by its key", () => {
    const s = withPage(frame(), "self", page(3, 3, 0, [v("Health", "100"), v("[Raw View]", "", 5)]));
    expect(variableAt(s, "items")?.reference).toBe(2);
    expect(variableAt(s, childKey("self", "[Raw View]"))?.reference).toBe(5);
    expect(variableAt(s, "nothing")).toBeNull();
  });

  it("opens again at the next stop what was expanded, by name", () => {
    const s = frame();
    const expanded = new Set(["self", "count", childKey("self", "Inventory")]);
    // `count` has no children; `self` is expanded and not read yet.
    expect(toRestore(s, "", expanded)).toEqual([{ key: "self", reference: 3 }]);
    const read = withPage(s, "self", page(3, 3, 0, [v("Inventory", "Num=2", 7), v("Health")]));
    expect(toRestore(read, "", expanded)).toEqual([]);
    expect(toRestore(read, "self", expanded)).toEqual([{ key: childKey("self", "Inventory"), reference: 7 }]);
    // Not twice while it loads.
    expect(toRestore(withLoading(read, childKey("self", "Inventory"), true), "self", expanded)).toEqual([]);
  });

  it("tells apart siblings of the same name", () => {
    const first = childKey("self", "Flags");
    const second = childKey("self", "Flags", 1);
    const third = childKey("self", "Flags", 2);
    let s = withPage(frame(), "self", page(3, 3, 0, [v("Flags", "a", 7), v("Health"), v("Flags", "b", 8)], true));
    // The rank goes on over the pages.
    s = withPage(s, "self", page(3, 3, 3, [v("Flags", "c", 9)]));
    const keys = localsRows(s, new Set(["self"])).map((r) => r.key);
    expect(keys).toEqual(["count", "items", "self", first, childKey("self", "Health"), second, third]);
    expect(new Set(keys).size).toBe(keys.length);
    expect([first, second, third].map((k) => variableAt(s, k)?.reference)).toEqual([7, 8, 9]);

    // Each expands on its own, with its own children.
    const expanded = new Set(["self", second]);
    s = withPage(s, second, page(3, 8, 0, [v("Bit")]));
    const rows = localsRows(s, expanded);
    expect(rows.filter((r) => r.kind === "variable" && r.expanded).map((r) => r.key)).toEqual(["self", second]);
    expect(rows[6]).toMatchObject({ key: childKey(second, "Bit"), depth: 2 });

    // At the next stop (other references), the same one opens again.
    let next = withPage(emptyLocals(4, 0), "", page(4, 1, 0, [v("self", "0x1", 20)]));
    next = withPage(next, "self", page(4, 20, 0, [v("Flags", "a", 21), v("Health"), v("Flags", "b", 22)]));
    expect(toRestore(next, "self", expanded)).toEqual([{ key: second, reference: 22 }]);
  });

  it("names the values that cannot be shown", () => {
    for (const u of ["optimizedAway", "unreadableMemory", "other"] as const) {
      expect(Object.keys(en)).toContain(unavailableKey(u));
    }
  });
});
