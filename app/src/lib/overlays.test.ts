import { describe, expect, it } from "vitest";
import { OverlayStack, shortcutUnderModal, type Overlay } from "./overlays";

/** An overlay that records when it is closed. */
function overlay(id: string, modal: boolean, closed: string[], canClose = () => true): Overlay {
  return {
    id,
    modal,
    close: () => {
      if (!canClose()) return false;
      closed.push(id);
    },
  };
}

describe("overlay stack", () => {
  it("closes only the topmost overlay on Escape", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    s.push(overlay("settings", true, closed));
    s.push(overlay("menu", false, closed));
    expect(s.escape()).toBe(true);
    expect(closed).toEqual(["menu"]);
    expect(s.ids()).toEqual(["settings"]);
    expect(s.escape()).toBe(true);
    expect(closed).toEqual(["menu", "settings"]);
    expect(s.escape()).toBe(false);
  });

  it("closes a menu over nothing", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    s.push(overlay("selection", false, closed));
    expect(s.escape()).toBe(true);
    expect(closed).toEqual(["selection"]);
    expect(s.top()).toBeNull();
  });

  it("lets a modal replace another and close the popovers", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    s.push(overlay("menu", false, closed));
    s.push(overlay("settings", true, closed));
    expect(closed).toEqual(["menu"]);
    s.push(overlay("quickOpen", true, closed));
    expect(closed).toEqual(["menu", "settings"]);
    expect(s.ids()).toEqual(["quickOpen"]);
  });

  it("keeps an overlay that refuses to close, and uses the key", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    let busy = true;
    s.push(overlay("clean", true, closed, () => !busy));
    expect(s.escape()).toBe(true);
    expect(closed).toEqual([]);
    expect(s.ids()).toEqual(["clean"]);
    busy = false;
    s.escape();
    expect(closed).toEqual(["clean"]);
  });

  it("moves an id pushed again to the top, once", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    s.push(overlay("a", false, closed));
    s.push(overlay("b", false, closed));
    s.push(overlay("a", false, closed));
    expect(s.ids()).toEqual(["b", "a"]);
  });

  it("removes what it pushed, not a newer entry with the same id", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    const removeOld = s.push(overlay("modal", true, closed));
    s.push(overlay("modal", true, closed));
    removeOld();
    expect(s.ids()).toEqual(["modal"]);
  });

  it("closes the popovers when an action runs, not the modal", () => {
    const s = new OverlayStack();
    const closed: string[] = [];
    s.push(overlay("settings", true, closed));
    s.push(overlay("menu", false, closed));
    s.closePopovers();
    expect(closed).toEqual(["menu"]);
    expect(s.ids()).toEqual(["settings"]);
  });
});

describe("shortcuts under a modal", () => {
  it("run everything with no modal (popovers block nothing)", () => {
    expect(shortcutUnderModal("play", null)).toBe("run");
    expect(shortcutUnderModal("close_tab", null)).toBe("run");
    expect(shortcutUnderModal("quick_open", null)).toBe("run");
  });

  it("ignore workspace actions under any modal", () => {
    for (const modal of ["palette", "settings", "quickOpen", "definitionPicker", "clean"] as const) {
      for (const action of ["play", "build", "stop", "close_tab", "toggle_sidebar", "debug_step_over", "navigate_back"]) {
        expect(shortcutUnderModal(action, modal)).toBe("ignore");
      }
    }
  });

  it("let another modal's shortcut replace the current modal", () => {
    expect(shortcutUnderModal("quick_open", "settings")).toBe("run");
    expect(shortcutUnderModal("quick_open", "palette")).toBe("run");
    expect(shortcutUnderModal("command_palette", "quickOpen")).toBe("run");
    expect(shortcutUnderModal("settings", "locationPicker")).toBe("run");
    expect(shortcutUnderModal("go_to_symbol", "outline")).toBe("run");
  });

  it("close the modal with the shortcut that opened it", () => {
    expect(shortcutUnderModal("command_palette", "palette")).toBe("close");
    expect(shortcutUnderModal("quick_open", "quickOpen")).toBe("close");
    expect(shortcutUnderModal("settings", "settings")).toBe("close");
  });

  it("do not toggle the modals that only open", () => {
    expect(shortcutUnderModal("debug_attach", "attach")).toBe("ignore");
    expect(shortcutUnderModal("unreal_deep_clean", "clean")).toBe("ignore");
  });
});
