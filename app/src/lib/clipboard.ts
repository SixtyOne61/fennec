// Every clipboard write in the app goes through `copyText`, so a copy gives
// the same feedback wherever it is triggered from: a short "Copied" tip where
// it happened (no toast), and one error toast when it fails.
import { errorMessage, t } from "./i18n.svelte";
import { showError, toast } from "./state.svelte";

/** Where the copy was triggered: the button clicked, or a point (a context menu's position). */
export type CopyAnchor = Element | { x: number; y: number };

export interface CopyOptions {
  /** Where to show "Copied". Default: the focused element, if any. */
  anchor?: CopyAnchor | null;
  /** Title of the error toast (default: the generic error title). */
  errorTitle?: string;
}

/** How long the "Copied" tip stays. */
export const COPIED_MS = 1000;

/**
 * Writes `text` (or what `text()` gives, e.g. a context built by the
 * backend) to the clipboard. Resolves to whether it worked; never rejects.
 */
export async function copyText(text: string | (() => Promise<string>), options: CopyOptions = {}): Promise<boolean> {
  // Taken now: after an await the focus may have moved (a menu closing).
  const anchor = options.anchor ?? focused();
  try {
    await navigator.clipboard.writeText(typeof text === "string" ? text : await text());
  } catch (e) {
    if (options.errorTitle) toast({ severity: "error", title: options.errorTitle, message: errorMessage(e) });
    else showError(e);
    return false;
  }
  if (anchor) showCopied(anchor);
  return true;
}

function focused(): Element | null {
  if (typeof document === "undefined") return null;
  const el = document.activeElement;
  return el && el !== document.body ? el : null;
}

/** The point the tip is centered on: above the element, or at the point. */
export function tipPoint(anchor: CopyAnchor): { x: number; y: number } {
  if (!("getBoundingClientRect" in anchor)) return { x: anchor.x, y: anchor.y };
  const r = anchor.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top };
}

let tip: HTMLElement | null = null;
let tipTimer: ReturnType<typeof setTimeout> | undefined;

/** Shows "Copied" over `anchor` for `COPIED_MS`; a new copy replaces the tip. */
function showCopied(anchor: CopyAnchor) {
  if (typeof document === "undefined") return;
  const { x, y } = tipPoint(anchor);
  tip?.remove();
  clearTimeout(tipTimer);
  const el = document.createElement("div");
  el.className = "copied-tip";
  el.setAttribute("role", "status");
  el.textContent = t("clipboard.copied");
  el.style.left = `${Math.max(4, Math.min(window.innerWidth - 4, x))}px`;
  el.style.top = `${Math.max(4, y)}px`;
  document.body.append(el);
  tip = el;
  if (anchor instanceof Element) anchor.setAttribute("data-copied", "");
  tipTimer = setTimeout(() => {
    el.remove();
    if (tip === el) tip = null;
    if (anchor instanceof Element) anchor.removeAttribute("data-copied");
  }, COPIED_MS);
}
