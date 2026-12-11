import { describe, expect, it } from "vitest";
import { actionsFor, bindingConflicts, captureKey, differsFromDefault, visibleBindings } from "./keys";

function ev(key: string, code: string, mods: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return { key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods } as KeyboardEvent;
}

describe("binding conflicts", () => {
  it("reports another action on the same combo, both ways", () => {
    const b = { build: "Ctrl+P", quick_open: "ctrl+p", play: "F5" };
    expect(bindingConflicts("build", b)).toEqual(["quick_open"]);
    expect(bindingConflicts("quick_open", b)).toEqual(["build"]);
    expect(bindingConflicts("play", b)).toEqual([]);
  });

  it("does not report a debug-session key sharing a key with another action (F5: Play / Continue)", () => {
    const b = { play: "F5", debug_continue: "F5", build: "Ctrl+Alt+Pause", debug_pause: "Ctrl+Alt+Pause" };
    expect(bindingConflicts("play", b)).toEqual([]);
    expect(bindingConflicts("debug_continue", b)).toEqual([]);
    expect(bindingConflicts("debug_pause", b)).toEqual([]);
  });

  it("reports two session keys of the same phase, not of different phases", () => {
    expect(bindingConflicts("debug_step_over", { debug_step_over: "F10", debug_step_into: "F10" })).toEqual(["debug_step_into"]);
    expect(bindingConflicts("debug_continue", { debug_continue: "F6", debug_pause: "F6" })).toEqual([]);
  });

  it("never reports unbound actions", () => {
    const b = { who_includes: "", reveal_active_file: "" };
    expect(bindingConflicts("who_includes", b)).toEqual([]);
  });
});

describe("shortcut capture", () => {
  it("cancels on Escape, unbinds on Backspace / Delete, binds anything else", () => {
    expect(captureKey(ev("Escape", "Escape"))).toEqual({ kind: "cancel" });
    expect(captureKey(ev("Backspace", "Backspace"))).toEqual({ kind: "unbind" });
    expect(captureKey(ev("Delete", "Delete"))).toEqual({ kind: "unbind" });
    expect(captureKey(ev("Delete", "Delete", { ctrlKey: true }))).toEqual({ kind: "bind", combo: "Ctrl+Delete" });
    expect(captureKey(ev("B", "KeyB", { ctrlKey: true }))).toEqual({ kind: "bind", combo: "Ctrl+B" });
    expect(captureKey(ev("Control", "ControlLeft", { ctrlKey: true }))).toBeNull();
  });

  it("an unbound action (saved as \"\") answers no key", () => {
    expect(actionsFor(ev("B", "KeyB", { ctrlKey: true }), { toggle_sidebar: "" })).toEqual([]);
  });
});

describe("shortcuts table", () => {
  const rows = [
    { action: "build", label: "Build", combo: "Ctrl+Shift+B" },
    { action: "debug", label: "Debug", combo: "Alt+F5" },
    { action: "play", label: "Play", combo: "F5" },
    { action: "explain_file", label: "Explain file", combo: "" },
  ];

  it("hides the actions of a module that is off", () => {
    const on = (m: string) => m === "ai";
    expect(visibleBindings(rows, "", on).map((r) => r.action)).toEqual(["build", "explain_file", "play"]);
  });

  it("filters by label or combo, case ignored", () => {
    const all = () => true;
    expect(visibleBindings(rows, "f5", all).map((r) => r.action)).toEqual(["debug", "play"]);
    expect(visibleBindings(rows, "BUI", all).map((r) => r.action)).toEqual(["build"]);
  });

  it("tells a changed binding from its default", () => {
    const defaults = { build: "Ctrl+Shift+B", who_includes: "" };
    expect(differsFromDefault("build", { build: "shift+ctrl+b" }, defaults)).toBe(false);
    expect(differsFromDefault("build", { build: "" }, defaults)).toBe(true);
    expect(differsFromDefault("who_includes", { who_includes: "" }, defaults)).toBe(false);
    expect(differsFromDefault("who_includes", { who_includes: "F2" }, defaults)).toBe(true);
  });
});
