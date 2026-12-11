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
    Delete: "Delete", Pause: "Pause", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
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

/** Action ids bound to the event, in the order of `bindings`. */
export function actionsFor(e: KeyboardEvent, bindings: Record<string, string>): string[] {
  const combo = comboFromEvent(e);
  if (!combo) return [];
  return Object.entries(bindings)
    .filter(([, keys]) => keys !== "" && normalizeCombo(keys) === combo)
    .map(([action]) => action);
}

/** Action id bound to the event, if any (the first one). */
export function actionFor(e: KeyboardEvent, bindings: Record<string, string>): string | null {
  return actionsFor(e, bindings)[0] ?? null;
}

/** Phase of a debug session, as `DebugPhase`. */
type SessionPhase = "none" | "starting" | "running" | "paused" | "ending";

/**
 * Keys of a debug session and the phase they apply in. They win over any
 * other action on the same key while they apply (F5: Continue while
 * paused) and give way to it otherwise (F5: Play).
 */
export const DEBUG_SESSION_KEYS: Record<string, SessionPhase> = {
  debug_continue: "paused",
  debug_step_over: "paused",
  debug_step_into: "paused",
  debug_step_out: "paused",
  debug_pause: "running",
};

/** The action a key runs among those bound to it (`actionsFor`), given the debug session's phase. */
export function pickAction(candidates: readonly string[], phase: SessionPhase): string | null {
  const session = candidates.find((a) => DEBUG_SESSION_KEYS[a] === phase);
  if (session) return session;
  const other = candidates.find((a) => !(a in DEBUG_SESSION_KEYS));
  // A session key alone on its key stays its action (enabled or not).
  return other ?? candidates[0] ?? null;
}

/**
 * Whether two actions may share a key without one hiding the other:
 * `pickAction` resolves a debug-session key against a non-session key by the
 * session's phase (F5: Play, or Continue while paused), and two session keys
 * of different phases likewise.
 */
function shareable(a: string, b: string): boolean {
  const pa = DEBUG_SESSION_KEYS[a];
  const pb = DEBUG_SESSION_KEYS[b];
  if ((pa === undefined) !== (pb === undefined)) return true;
  return pa !== undefined && pa !== pb;
}

/**
 * The other actions bound to the same combo as `action` that would hide it,
 * or that it would hide: what Settings reports as "Also bound to". Unbound
 * (`""`) never conflicts, nor do the pairs `pickAction` resolves.
 */
export function bindingConflicts(action: string, bindings: Record<string, string>): string[] {
  const own = bindings[action];
  if (!own) return [];
  const combo = normalizeCombo(own);
  return Object.entries(bindings)
    .filter(([other, keys]) => other !== action && keys !== "" && normalizeCombo(keys) === combo && !shareable(action, other))
    .map(([other]) => other);
}

/** What a key pressed while capturing a shortcut does: cancel, unbind, a new combo, or nothing yet (a lone modifier). */
export type Capture = { kind: "cancel" } | { kind: "unbind" } | { kind: "bind"; combo: string } | null;

/** Escape cancels; Backspace / Delete without modifier unbinds; any other combo binds. */
export function captureKey(e: KeyboardEvent): Capture {
  const plain = !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey;
  if (e.key === "Escape") return { kind: "cancel" };
  if ((e.key === "Backspace" || e.key === "Delete") && plain) return { kind: "unbind" };
  const combo = comboFromEvent(e);
  return combo ? { kind: "bind", combo } : null;
}

/** The module whose actions these are: hidden from Settings while the module is off. */
const ACTION_MODULES: Record<string, string> = {
  debug: "debug",
  debug_attach: "debug",
  debug_continue: "debug",
  debug_pause: "debug",
  debug_step_over: "debug",
  debug_step_into: "debug",
  debug_step_out: "debug",
  debug_panel: "debug",
  toggle_breakpoint: "debug",
  remove_all_breakpoints: "debug",
  explain_symbol: "ai",
  explain_file: "ai",
  explain_error: "ai",
  ask_project: "ai",
  toggle_ai_panel: "ai",
};

/** The module the action `id` belongs to, if any. */
export function actionModule(id: string): string | null {
  return ACTION_MODULES[id] ?? null;
}

/** A row of the Settings shortcuts table. */
export interface BindingRow {
  action: string;
  label: string;
  combo: string;
}

/**
 * The rows Settings lists: those of an enabled module (or of none), matching
 * `query` in their label or their combo (case ignored), by label.
 */
export function visibleBindings(rows: BindingRow[], query: string, moduleOn: (id: string) => boolean): BindingRow[] {
  const q = query.trim().toLowerCase();
  return rows
    .filter((r) => {
      const m = actionModule(r.action);
      return m == null || moduleOn(m);
    })
    .filter((r) => !q || r.label.toLowerCase().includes(q) || r.combo.toLowerCase().includes(q))
    .sort((a, b) => a.label.localeCompare(b.label));
}

/** Whether the binding of `action` differs from its default (an action without default: from unbound). */
export function differsFromDefault(action: string, bindings: Record<string, string>, defaults: Record<string, string>): boolean {
  const n = (k: string | undefined) => (k ? normalizeCombo(k) : "");
  return n(bindings[action]) !== n(defaults[action]);
}
