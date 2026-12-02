// Toast cap and history rules, kept pure for tests.

/** Toasts on screen at once (crash toasts may exceed it). */
export const MAX_SHOWN = 5;
/** Entries kept in the session history. */
export const MAX_HISTORY = 100;

interface HasSeverity {
  severity: string;
}

/**
 * Applies the on-screen cap to `list` (oldest first): the oldest non-crash
 * toasts go first; a crash toast is never dropped, only dismissed by the user.
 */
export function capToasts<T extends HasSeverity>(list: T[], max = MAX_SHOWN): { shown: T[]; dropped: T[] } {
  let excess = list.length - max;
  if (excess <= 0) return { shown: list, dropped: [] };
  const shown: T[] = [];
  const dropped: T[] = [];
  for (const x of list) {
    if (excess > 0 && x.severity !== "crash") {
      dropped.push(x);
      excess--;
    } else {
      shown.push(x);
    }
  }
  return { shown, dropped };
}

/** Adds `items` to `history` (newest first), keeping at most `max` entries. */
export function addToHistory<T>(history: T[], items: T[], max = MAX_HISTORY): T[] {
  if (items.length === 0) return history;
  return [...[...items].reverse(), ...history].slice(0, max);
}
