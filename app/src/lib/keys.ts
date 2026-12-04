/** Key combos as written in settings: `Ctrl+Shift+B`, `F5`, `Ctrl+,`. */

const MODIFIERS = ["Ctrl", "Alt", "Shift", "Meta"] as const;

function keyName(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  if (/^F\d{1,2}$/.test(e.key)) return e.key;
  if (e.code.startsWith("Key")) return e.code.slice(3);
  if (e.code.startsWith("Digit")) return e.code.slice(5);
  const named: Record<string, string> = {
    Comma: ",", Period: ".", Slash: "/", Backquote: "`", Minus: "-", Equal: "=",
    Enter: "Enter", Escape: "Escape", Space: "Space", Tab: "Tab", Backspace: "Backspace",
    Delete: "Delete", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
  };
  return named[e.code] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
}

/** The combo for a key event, or null for a lone modifier. */
export function comboFromEvent(e: KeyboardEvent): string | null {
  const key = keyName(e);
  if (!key) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Meta"].filter(Boolean);
  return [...mods, key].join("+");
}

/** Normalizes user-written combos (`shift+ctrl+b` -> `Ctrl+Shift+B`). */
export function normalizeCombo(combo: string): string {
  const parts = combo.split("+").map((p) => p.trim()).filter(Boolean);
  // A trailing "+" key ("Ctrl++") leaves an empty part: keep it as "+".
  if (combo.endsWith("++")) parts.push("+");
  const mods = MODIFIERS.filter((m) => parts.some((p) => p.toLowerCase() === m.toLowerCase() || (m === "Ctrl" && p.toLowerCase() === "control")));
  const key = parts.find((p) => !MODIFIERS.some((m) => m.toLowerCase() === p.toLowerCase()) && p.toLowerCase() !== "control") ?? "";
  const k = key.length === 1 ? key.toUpperCase() : key;
  return [...mods, k].join("+");
}

/**
 * Whether the event types a character with AltGr, which Windows reports as
 * Ctrl+Alt (AltGr+E is € on a French keyboard): the key gives another
 * character than the one written on it. In a text field such a key is text,
 * not a shortcut like Ctrl+Alt+E.
 */
export function typesAltGrCharacter(e: KeyboardEvent): boolean {
  if (!e.ctrlKey || !e.altKey || e.metaKey || e.key.length !== 1) return false;
  return e.key.toUpperCase() !== keyName(e);
}

/** A field the user types in (input, text area, editable content). */
export function isTextField(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || typeof el.tagName !== "string") return false;
  return el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable === true;
}

/** Action id bound to the event, if any. */
export function actionFor(e: KeyboardEvent, bindings: Record<string, string>): string | null {
  const combo = comboFromEvent(e);
  if (!combo) return null;
  for (const [action, keys] of Object.entries(bindings)) {
    if (normalizeCombo(keys) === combo) return action;
  }
  return null;
}
