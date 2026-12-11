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

interface ToastLike extends HasSeverity {
  title: string;
  message: string;
}

/**
 * Where a new toast `x` goes given the toasts on screen (oldest first).
 * While the history is open it goes straight there and the screen is left
 * alone. Otherwise an identical toast on screen is replaced (no copies
 * stacked) and the cap applies. `removed`: toasts that leave the screen (their
 * countdown stops); `toHistory`: the ones to record in the history.
 */
export function admitToast<T extends ToastLike>(list: T[], x: T, historyOpen: boolean): { shown: T[]; removed: T[]; toHistory: T[] } {
  if (historyOpen) return { shown: list, removed: [], toHistory: [x] };
  const same = list.find((o) => o.severity === x.severity && o.title === x.title && o.message === x.message);
  const rest = same ? list.filter((o) => o !== same) : list;
  const { shown, dropped } = capToasts([...rest, x]);
  return { shown, removed: same ? [same, ...dropped] : dropped, toHistory: dropped };
}

/** Adds `items` to `history` (newest first), keeping at most `max` entries. */
export function addToHistory<T>(history: T[], items: T[], max = MAX_HISTORY): T[] {
  if (items.length === 0) return history;
  return [...[...items].reverse(), ...history].slice(0, max);
}

/** Time a non-sticky toast stays on screen. */
export const TOAST_MS = 8000;
/** Time left at least when a paused toast resumes (hover or focus left it). */
export const MIN_RESUME_MS = 3000;

/** Why a timer is paused: the pointer over the toast, focus in it, the history open. */
export type ToastHold = "hover" | "focus" | "history";

interface TimerEntry {
  remaining: number;
  /** When the running countdown started (`Date.now()`); `null` while paused. */
  startedAt: number | null;
  handle: ReturnType<typeof setTimeout> | null;
  holds: Set<ToastHold>;
}

/**
 * Countdowns of the toasts on screen. A toast's countdown pauses while any
 * hold applies to it (its own, or one on all of them) and resumes with at
 * least `minResume` left; at zero `onExpire` dismisses it.
 */
export class ToastTimers {
  private entries = new Map<number, TimerEntry>();
  private globalHolds = new Set<ToastHold>();

  constructor(
    private readonly onExpire: (id: number) => void,
    private readonly duration = TOAST_MS,
    private readonly minResume = MIN_RESUME_MS,
  ) {}

  /** Starts (or restarts) the countdown of toast `id`. */
  start(id: number) {
    this.cancel(id);
    const e: TimerEntry = { remaining: this.duration, startedAt: null, handle: null, holds: new Set() };
    this.entries.set(id, e);
    this.run(id, e);
  }

  /** Forgets toast `id` (dismissed or dropped). */
  cancel(id: number) {
    const e = this.entries.get(id);
    if (e?.handle != null) clearTimeout(e.handle);
    this.entries.delete(id);
  }

  /** Pauses toast `id` for `reason`; no-op for a toast without countdown (sticky). */
  hold(id: number, reason: ToastHold) {
    const e = this.entries.get(id);
    if (!e) return;
    e.holds.add(reason);
    this.pause(e);
  }

  /** Lifts `reason` from toast `id`; it resumes when nothing holds it anymore. */
  release(id: number, reason: ToastHold) {
    const e = this.entries.get(id);
    if (!e || !e.holds.delete(reason)) return;
    this.resume(id, e);
  }

  /** Pauses every toast, present and future, for `reason`. */
  holdAll(reason: ToastHold) {
    this.globalHolds.add(reason);
    for (const e of this.entries.values()) this.pause(e);
  }

  /** Lifts a `holdAll`. */
  releaseAll(reason: ToastHold) {
    if (!this.globalHolds.delete(reason)) return;
    for (const [id, e] of this.entries) this.resume(id, e);
  }

  /** Whether toast `id` counts down now. */
  running(id: number): boolean {
    return this.entries.get(id)?.handle != null;
  }

  /** Time left for toast `id`, `null` without countdown. */
  remaining(id: number): number | null {
    const e = this.entries.get(id);
    if (!e) return null;
    return e.startedAt == null ? e.remaining : Math.max(0, e.remaining - (Date.now() - e.startedAt));
  }

  private held(e: TimerEntry) {
    return e.holds.size > 0 || this.globalHolds.size > 0;
  }

  private pause(e: TimerEntry) {
    if (e.handle == null || e.startedAt == null) return;
    clearTimeout(e.handle);
    e.remaining = Math.max(0, e.remaining - (Date.now() - e.startedAt));
    e.handle = null;
    e.startedAt = null;
  }

  private resume(id: number, e: TimerEntry) {
    if (e.handle != null || this.held(e)) return;
    e.remaining = Math.max(e.remaining, this.minResume);
    this.run(id, e);
  }

  private run(id: number, e: TimerEntry) {
    if (this.held(e)) return;
    e.startedAt = Date.now();
    e.handle = setTimeout(() => {
      this.entries.delete(id);
      this.onExpire(id);
    }, e.remaining);
  }
}
