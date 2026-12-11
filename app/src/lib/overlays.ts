/**
 * Overlays: the one modal (palette, Go to file, a picker, Settings…) and the
 * popovers and menus (build selection, toast history, toolbar menus, context
 * menu). One stack decides which of them Escape closes, and one rule decides
 * which shortcuts run while they are open.
 */

/** The modals; at most one is open (`app.modal`). */
export type ModalKind =
  | "palette"
  | "quickOpen"
  | "symbolSearch"
  | "outline"
  | "settings"
  | "attach"
  | "clean"
  | "projectPicker"
  | "definitionPicker"
  | "locationPicker"
  | "closeProject";

export interface Overlay {
  /** One entry per id: pushing an id again moves it to the top. */
  id: string;
  /** A modal; otherwise a popover or a menu. */
  modal: boolean;
  /** Closes it; `false` when it cannot close now (a clean running). */
  close: () => boolean | void;
}

export class OverlayStack {
  private entries: Overlay[] = [];

  /**
   * Puts an overlay on top and returns what removes it (an `$effect`'s
   * cleanup). A modal closes the popovers and the other modal: it is opened
   * by an action, and an action closes them.
   */
  push(overlay: Overlay): () => void {
    this.entries = this.entries.filter((o) => o.id !== overlay.id);
    if (overlay.modal) {
      const others = this.entries;
      this.entries = [];
      for (const o of others) o.close();
    }
    this.entries.push(overlay);
    return () => this.remove(overlay);
  }

  /** Removes this overlay (not another one pushed since with the same id). */
  remove(overlay: Overlay) {
    this.entries = this.entries.filter((o) => o !== overlay);
  }

  top(): Overlay | null {
    return this.entries.at(-1) ?? null;
  }

  /** Ids from bottom to top. */
  ids(): string[] {
    return this.entries.map((o) => o.id);
  }

  /** Escape: closes the topmost overlay. Whether there was one (the key is used). */
  escape(): boolean {
    const top = this.top();
    if (!top) return false;
    if (top.close() !== false) this.remove(top);
    return true;
  }

  /** Closes the popovers and menus, not the modal: an action ran. */
  closePopovers() {
    const popovers = this.entries.filter((o) => !o.modal);
    this.entries = this.entries.filter((o) => o.modal);
    for (const o of popovers) o.close();
  }
}

/** The window's overlays. */
export const overlays = new OverlayStack();

/** Actions that open a modal: under another modal they replace it. */
export const MODAL_OPENERS: Readonly<Record<string, ModalKind>> = {
  command_palette: "palette",
  quick_open: "quickOpen",
  go_to_symbol: "symbolSearch",
  file_outline: "outline",
  settings: "settings",
  debug_attach: "attach",
  unreal_deep_clean: "clean",
};

/** Modals whose own shortcut closes them again (Ctrl+Shift+P in the palette). */
const TOGGLED: ReadonlySet<ModalKind> = new Set(["palette", "quickOpen", "symbolSearch", "outline", "settings"]);

/**
 * What a bound shortcut does given the open modal: `run` it, `close` the
 * modal it opened (a toggle), or `ignore` it. Under a modal only the actions
 * that open a modal run (and replace it); the ones acting on the workspace
 * (play, build, close tab, debug steps…) wait. Popovers block nothing.
 */
export function shortcutUnderModal(action: string, modal: ModalKind | null): "run" | "close" | "ignore" {
  if (modal == null) return "run";
  const opens = MODAL_OPENERS[action];
  if (opens == null) return "ignore";
  if (opens === modal) return TOGGLED.has(modal) ? "close" : "ignore";
  return "run";
}
