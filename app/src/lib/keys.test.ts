import { describe, expect, it } from "vitest";
import { actionFor, comboFromEvent, isTextField, normalizeCombo, typesAltGrCharacter } from "./keys";

function ev(key: string, code: string, mods: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return { key, code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods } as KeyboardEvent;
}

describe("keys", () => {
  it("builds combos from events", () => {
    expect(comboFromEvent(ev("F5", "F5"))).toBe("F5");
    expect(comboFromEvent(ev("B", "KeyB", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+B");
    expect(comboFromEvent(ev(",", "Comma", { ctrlKey: true }))).toBe("Ctrl+,");
    expect(comboFromEvent(ev("Shift", "ShiftLeft", { shiftKey: true }))).toBeNull();
  });

  it("normalizes written combos", () => {
    expect(normalizeCombo("shift+ctrl+b")).toBe("Ctrl+Shift+B");
    expect(normalizeCombo("Control+F5")).toBe("Ctrl+F5");
  });

  it("finds the bound action", () => {
    const bindings = { play: "F5", run_without_build: "Ctrl+F5", build: "Ctrl+Shift+B" };
    expect(actionFor(ev("F5", "F5"), bindings)).toBe("play");
    expect(actionFor(ev("F5", "F5", { ctrlKey: true }), bindings)).toBe("run_without_build");
    expect(actionFor(ev("b", "KeyB", { ctrlKey: true, shiftKey: true }), bindings)).toBe("build");
    expect(actionFor(ev("x", "KeyX"), bindings)).toBeNull();
  });

  it("tells AltGr text from Ctrl+Alt shortcuts", () => {
    // AltGr+E on a French keyboard: €, reported as Ctrl+Alt.
    expect(typesAltGrCharacter(ev("€", "KeyE", { ctrlKey: true, altKey: true }))).toBe(true);
    expect(typesAltGrCharacter(ev("@", "Digit0", { ctrlKey: true, altKey: true }))).toBe(true);
    // A real Ctrl+Alt+E.
    expect(typesAltGrCharacter(ev("e", "KeyE", { ctrlKey: true, altKey: true }))).toBe(false);
    expect(typesAltGrCharacter(ev("€", "KeyE", { ctrlKey: true }))).toBe(false);
    expect(actionFor(ev("e", "KeyE", { ctrlKey: true, altKey: true }), { explain_symbol: "Ctrl+Alt+E" })).toBe("explain_symbol");
  });

  it("knows the fields the user types in", () => {
    expect(isTextField({ tagName: "INPUT" } as unknown as EventTarget)).toBe(true);
    expect(isTextField({ tagName: "TEXTAREA" } as unknown as EventTarget)).toBe(true);
    expect(isTextField({ tagName: "DIV", isContentEditable: true } as unknown as EventTarget)).toBe(true);
    // The read-only code viewer is not one.
    expect(isTextField({ tagName: "DIV", isContentEditable: false } as unknown as EventTarget)).toBe(false);
    expect(isTextField(null)).toBe(false);
  });
});
