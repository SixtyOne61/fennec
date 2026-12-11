// When the bottom panel may switch tab by itself. The user's reading wins:
// a process start never takes them away from Problems.
import type { Pane } from "./ipc";

export type Tab = Pane | "problems";

const CONSOLE_TABS: readonly Tab[] = ["build", "run", "editor", "debug"];

/**
 * Bottom tabs, in display order. `debug`: the `debug` module is on (its
 * console is shown for Unreal projects only in this phase).
 */
export function tabsFor(provider: string | undefined, debug = false): Tab[] {
  if (provider !== "unreal") return ["build", "run", "problems"];
  return debug ? ["editor", "build", "run", "debug", "problems"] : ["editor", "build", "run", "problems"];
}

/** Tab shown when a project opens with no saved layout. */
export function defaultTab(provider: string | undefined): Tab {
  return provider === "unreal" ? "editor" : "build";
}

/**
 * Tab to show when a process starts writing to `target`, or `null` to stay
 * (the target then gets an activity badge). Switches only from a console tab,
 * or from an empty Problems panel.
 */
export function tabOnStart(current: Tab, target: Tab, problemCount: number): Tab | null {
  if (current === target) return target;
  if (CONSOLE_TABS.includes(current) || problemCount === 0) return target;
  return null;
}

/**
 * Tab to show when a build ends, or `null` to stay. A failed build shows
 * Problems, unless the user changed tab while it ran (`shownAtStart` is the
 * tab shown right after the build started).
 */
export function tabOnBuildEnd(current: Tab, shownAtStart: Tab, failed: boolean): Tab | null {
  if (!failed || current !== shownAtStart) return null;
  return "problems";
}

/**
 * Tab shown by "Toggle problems" (Ctrl+Shift+M): Problems, or, while it is
 * shown, the bottom tab shown before it (`previous`), if it still exists,
 * else the first other tab of `available`.
 */
export function toggleProblemsTab(current: Tab, previous: Tab | null, available: readonly Tab[]): Tab {
  if (current !== "problems") return "problems";
  if (previous && previous !== "problems" && available.includes(previous)) return previous;
  return available.find((t) => t !== "problems") ?? "problems";
}

/**
 * The bottom panel after an automatic tab switch to `next` (`tabOnStart`,
 * `tabOnBuildEnd`, a debug stop; `null`: stay). A collapsed panel opens
 * again only when the tab actually changes.
 */
export function autoSwitch(current: Tab, next: Tab | null, collapsed: boolean): { tab: Tab; collapsed: boolean } {
  if (!next || next === current) return { tab: current, collapsed };
  return { tab: next, collapsed: false };
}
