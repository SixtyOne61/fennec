// The command palette's list: which commands, in which order.

/** What the palette needs to know of a command. */
export interface PaletteCommand {
  id: string;
  label: string;
  enabled: boolean;
}

/** How many commands the palette remembers as recent. */
export const MAX_RECENT_COMMANDS = 5;

/** Subsequence match: "bld" matches "Build". 0: no match. */
export function score(label: string, q: string): number {
  if (!q) return 1;
  const l = label.toLowerCase();
  const query = q.toLowerCase();
  let pos = 0;
  let s = 0;
  for (const ch of query) {
    const i = l.indexOf(ch, pos);
    if (i < 0) return 0;
    s += i === pos ? 2 : 1;
    pos = i + 1;
  }
  return s + (l.startsWith(query) ? 5 : 0);
}

/**
 * The palette's rows. With a query: the matching commands, enabled ones
 * first, each group by score. Without: the recent ones first (most recent
 * first), then the enabled ones, then the disabled ones. The palette itself
 * is never listed.
 */
export function paletteItems<T extends PaletteCommand>(commands: T[], query: string, recent: readonly string[]): T[] {
  const listed = commands.filter((c) => c.id !== "command_palette");
  const q = query.trim();
  if (!q) {
    const byId = new Map(listed.map((c) => [c.id, c]));
    const first = recent.map((id) => byId.get(id)).filter((c): c is T => c != null);
    const rest = listed.filter((c) => !recent.includes(c.id));
    return [...first, ...rest.filter((c) => c.enabled), ...rest.filter((c) => !c.enabled)];
  }
  return listed
    .map((c) => ({ c, s: score(c.label, q) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => Number(b.c.enabled) - Number(a.c.enabled) || b.s - a.s)
    .map((x) => x.c);
}

/** `recent` with `id` run just now: first, once, at most `MAX_RECENT_COMMANDS`. */
export function pushRecent(recent: readonly string[], id: string): string[] {
  if (id === "command_palette") return [...recent];
  return [id, ...recent.filter((r) => r !== id)].slice(0, MAX_RECENT_COMMANDS);
}
