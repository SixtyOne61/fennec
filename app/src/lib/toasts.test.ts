import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { addToHistory, admitToast, capToasts, MIN_RESUME_MS, TOAST_MS, ToastTimers } from "./toasts";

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

describe("admitToast", () => {
  const msg = (id: number, title = "t", severity = "error") => ({ id, severity, title, message: "m" });

  it("puts a new toast on screen", () => {
    const r = admitToast([msg(1, "a")], msg(2, "b"), false);
    expect(r.shown.map((x) => x.id)).toEqual([1, 2]);
    expect(r.removed).toEqual([]);
    expect(r.toHistory).toEqual([]);
  });

  it("replaces an identical toast instead of stacking a copy", () => {
    const r = admitToast([msg(1), msg(2, "b")], msg(3), false);
    expect(r.shown.map((x) => x.id)).toEqual([2, 3]);
    expect(r.removed.map((x) => x.id)).toEqual([1]);
    expect(r.toHistory).toEqual([]);
  });

  it("records the toasts the cap drops", () => {
    const list = [1, 2, 3, 4, 5].map((i) => msg(i, `t${i}`));
    const r = admitToast(list, msg(6, "t6"), false);
    expect(r.shown.map((x) => x.id)).toEqual([2, 3, 4, 5, 6]);
    expect(r.removed.map((x) => x.id)).toEqual([1]);
    expect(r.toHistory.map((x) => x.id)).toEqual([1]);
  });

  it("sends a new toast straight to the history while it is open", () => {
    const list = [msg(1)];
    const r = admitToast(list, msg(2), true);
    expect(r.shown).toBe(list);
    expect(r.removed).toEqual([]);
    expect(r.toHistory.map((x) => x.id)).toEqual([2]);
  });
});

describe("ToastTimers", () => {
  let expired: number[];
  let timers: ToastTimers;

  beforeEach(() => {
    vi.useFakeTimers();
    expired = [];
    timers = new ToastTimers((id) => expired.push(id));
  });
  afterEach(() => vi.useRealTimers());

  it("expires a toast after its duration", () => {
    timers.start(1);
    vi.advanceTimersByTime(TOAST_MS - 1);
    expect(expired).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(expired).toEqual([1]);
    expect(timers.remaining(1)).toBeNull();
  });

  it("pauses while hovered, however long", () => {
    timers.start(1);
    vi.advanceTimersByTime(2000);
    timers.hold(1, "hover");
    vi.advanceTimersByTime(15000);
    expect(expired).toEqual([]);
    expect(timers.running(1)).toBe(false);
    expect(timers.remaining(1)).toBe(TOAST_MS - 2000);
  });

  it("resumes with the time left when more than the minimum", () => {
    timers.start(1);
    vi.advanceTimersByTime(2000);
    timers.hold(1, "hover");
    vi.advanceTimersByTime(5000);
    timers.release(1, "hover");
    vi.advanceTimersByTime(TOAST_MS - 2000 - 1);
    expect(expired).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(expired).toEqual([1]);
  });

  it("resumes with at least the minimum left", () => {
    timers.start(1);
    vi.advanceTimersByTime(TOAST_MS - 500);
    timers.hold(1, "hover");
    timers.release(1, "hover");
    expect(timers.remaining(1)).toBe(MIN_RESUME_MS);
    vi.advanceTimersByTime(MIN_RESUME_MS - 1);
    expect(expired).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(expired).toEqual([1]);
  });

  it("stays paused while focus remains after the pointer left", () => {
    timers.start(1);
    timers.hold(1, "hover");
    timers.hold(1, "focus");
    timers.release(1, "hover");
    vi.advanceTimersByTime(20000);
    expect(expired).toEqual([]);
    timers.release(1, "focus");
    expect(timers.running(1)).toBe(true);
  });

  it("ignores a release without a hold", () => {
    timers.start(1);
    vi.advanceTimersByTime(6000);
    timers.release(1, "hover");
    expect(timers.remaining(1)).toBe(TOAST_MS - 6000);
  });

  it("does nothing for a toast without countdown (sticky)", () => {
    timers.hold(9, "hover");
    timers.release(9, "hover");
    vi.advanceTimersByTime(60000);
    expect(expired).toEqual([]);
    expect(timers.remaining(9)).toBeNull();
  });

  it("cancels a countdown", () => {
    timers.start(1);
    timers.cancel(1);
    vi.advanceTimersByTime(TOAST_MS * 2);
    expect(expired).toEqual([]);
  });

  it("restarts the countdown of a replaced toast", () => {
    timers.start(1);
    vi.advanceTimersByTime(6000);
    timers.start(1);
    vi.advanceTimersByTime(6000);
    expect(expired).toEqual([]);
    vi.advanceTimersByTime(TOAST_MS - 6000);
    expect(expired).toEqual([1]);
  });

  describe("history open", () => {
    it("pauses every toast and resumes them on close", () => {
      timers.start(1);
      vi.advanceTimersByTime(7000);
      timers.start(2);
      timers.holdAll("history");
      vi.advanceTimersByTime(60000);
      expect(expired).toEqual([]);
      timers.releaseAll("history");
      expect(timers.remaining(1)).toBe(MIN_RESUME_MS);
      expect(timers.remaining(2)).toBe(TOAST_MS);
      vi.advanceTimersByTime(MIN_RESUME_MS);
      expect(expired).toEqual([1]);
      vi.advanceTimersByTime(TOAST_MS - MIN_RESUME_MS);
      expect(expired).toEqual([1, 2]);
    });

    it("keeps a toast started meanwhile paused until it closes", () => {
      timers.holdAll("history");
      timers.start(1);
      vi.advanceTimersByTime(60000);
      expect(timers.running(1)).toBe(false);
      timers.releaseAll("history");
      vi.advanceTimersByTime(TOAST_MS);
      expect(expired).toEqual([1]);
    });

    it("keeps a hovered toast paused when the history closes", () => {
      timers.start(1);
      timers.hold(1, "hover");
      timers.holdAll("history");
      timers.releaseAll("history");
      vi.advanceTimersByTime(60000);
      expect(expired).toEqual([]);
      timers.release(1, "hover");
      expect(timers.running(1)).toBe(true);
    });

    it("does not resume a hovered toast while the history is open", () => {
      timers.start(1);
      timers.holdAll("history");
      timers.hold(1, "hover");
      timers.release(1, "hover");
      expect(timers.running(1)).toBe(false);
    });
  });
});
