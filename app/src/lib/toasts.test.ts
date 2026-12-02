import { describe, expect, it } from "vitest";
import { addToHistory, capToasts } from "./toasts";

const toast = (id: number, severity = "error") => ({ id, severity });

describe("capToasts", () => {
  it("keeps everything under the cap", () => {
    const list = [toast(1), toast(2)];
    expect(capToasts(list, 5)).toEqual({ shown: list, dropped: [] });
  });

  it("drops the oldest toasts first", () => {
    const { shown, dropped } = capToasts([1, 2, 3, 4, 5, 6].map((i) => toast(i)), 5);
    expect(shown.map((x) => x.id)).toEqual([2, 3, 4, 5, 6]);
    expect(dropped.map((x) => x.id)).toEqual([1]);
  });

  it("never drops a crash toast", () => {
    const list = [toast(1, "crash"), toast(2), toast(3), toast(4), toast(5), toast(6)];
    const { shown, dropped } = capToasts(list, 5);
    expect(shown.map((x) => x.id)).toEqual([1, 3, 4, 5, 6]);
    expect(dropped.map((x) => x.id)).toEqual([2]);
  });

  it("lets crash toasts exceed the cap", () => {
    const list = [1, 2, 3, 4, 5, 6].map((i) => toast(i, "crash"));
    expect(capToasts(list, 5).shown).toHaveLength(6);
  });
});

describe("addToHistory", () => {
  it("puts the newest first and keeps at most max entries", () => {
    let h: number[] = [];
    h = addToHistory(h, [1, 2]);
    expect(h).toEqual([2, 1]);
    h = addToHistory(h, [3], 2);
    expect(h).toEqual([3, 2]);
  });
});
