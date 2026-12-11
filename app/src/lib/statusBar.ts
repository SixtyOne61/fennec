// Status bar items that give way when the bar is too narrow: the lowest
// priority collapses first to its icon (its text in the tooltip), and once
// every one of them is an icon, the lowest priority hides first. The build /
// run / debug state, the crash segment, the counters and the bell never do.

/** Collapsible items, lowest priority first. */
export const STATUS_PRIORITY = ["update", "engine", "index", "semantic", "ai", "editor"] as const;
export type StatusItemId = (typeof STATUS_PRIORITY)[number];
export type StatusMode = "full" | "icon" | "hidden";

/** A collapsible item present in the bar: its widths (gap included) in each mode. */
export interface StatusItem {
  id: StatusItemId;
  full: number;
  icon: number;
}

/**
 * The mode of each item so that `fixed` (the items that never give way) and
 * the shown ones fit in `available` pixels. Items not listed are absent.
 */
export function statusModes(available: number, fixed: number, items: readonly StatusItem[]): Partial<Record<StatusItemId, StatusMode>> {
  const order = [...items].sort((a, b) => STATUS_PRIORITY.indexOf(a.id) - STATUS_PRIORITY.indexOf(b.id));
  const modes: Partial<Record<StatusItemId, StatusMode>> = {};
  for (const i of order) modes[i.id] = "full";
  const width = () => order.reduce((n, i) => n + (modes[i.id] === "full" ? i.full : modes[i.id] === "icon" ? i.icon : 0), fixed);
  for (const step of ["icon", "hidden"] as const) {
    for (const i of order) {
      if (width() <= available) return modes;
      modes[i.id] = step;
    }
  }
  return modes;
}
