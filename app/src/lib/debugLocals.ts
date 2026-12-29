// The Locals section of the Debug panel (module `debug`), as pure state:
// the selected frame's variables as a tree read on demand. A value's
// children are read when it is expanded, by pages of 100 ("Load more");
// what was expanded stays expanded at the next stop (by name, and rank among
// siblings of the same name), so stepping keeps the tree open. Imported only by `debug.svelte.ts` and the panel.
import type { DebugUnavailable, DebugVariable, DebugVariables } from "./ipc";

/** The children read so far of one value (or of the frame: key ""). */
export interface LocalsChildren {
  /** The host's reference they are read with ("Load more"). */
  reference: number;
  variables: DebugVariable[];
  /** More follow. */
  more: boolean;
}

export interface LocalsState {
  /** The stop (`DebugStop.seq`) and the frame (its index) they belong to. */
  stop: number;
  frame: number;
  /** Children read, by the key of their parent ("" for the frame's locals). */
  children: Record<string, LocalsChildren>;
  /** Keys whose children are being read. */
  loading: string[];
  /** Why the locals could not be read. */
  error: string | null;
}

export function emptyLocals(stop: number, frame: number): LocalsState {
  return { stop, frame, children: {}, loading: [""], error: null };
}

/**
 * The key of a value: the names from the frame down to it. Siblings can
 * share a name (a `UObject` has one `StaticClassFlags` per base class, a
 * local can shadow another): `rank` tells them apart, 0 for the first.
 */
export function childKey(parent: string, name: string, rank = 0): string {
  const own = rank === 0 ? name : `${name}\0${rank}`;
  return parent === "" ? own : `${parent}\n${own}`;
}

/** The variables read under `parent`, each with its key (unique). */
function keyedChildren(s: LocalsState, parent: string): { key: string; variable: DebugVariable }[] {
  const seen = new Map<string, number>();
  return (s.children[parent]?.variables ?? []).map((variable) => {
    const rank = seen.get(variable.name) ?? 0;
    seen.set(variable.name, rank + 1);
    return { key: childKey(parent, variable.name, rank), variable };
  });
}

/** `s` with `key` loading (or no longer). */
export function withLoading(s: LocalsState, key: string, loading: boolean): LocalsState {
  const others = s.loading.filter((k) => k !== key);
  return { ...s, loading: loading ? [...others, key] : others };
}

/**
 * `s` with a page of the children of `parent` added: the first page, or
 * the one that follows those read. A page of another stop, or one that
 * does not follow, changes nothing.
 */
export function withPage(s: LocalsState, parent: string, page: DebugVariables): LocalsState {
  if (page.stop !== s.stop) return s;
  const had = s.children[parent];
  const read = had?.variables.length ?? 0;
  if (page.start !== read) return s;
  const children: LocalsChildren = {
    reference: page.reference,
    variables: [...(had?.variables ?? []), ...page.variables],
    more: page.more,
  };
  return withLoading({ ...s, children: { ...s.children, [parent]: children }, error: null }, parent, false);
}

/** The variable at `key`, if read. */
export function variableAt(s: LocalsState, key: string): DebugVariable | null {
  const cut = key.lastIndexOf("\n");
  const parent = cut < 0 ? "" : key.slice(0, cut);
  return keyedChildren(s, parent).find((c) => c.key === key)?.variable ?? null;
}

/** The values under `parent` that were expanded before and whose children are not read yet. */
export function toRestore(s: LocalsState, parent: string, expanded: ReadonlySet<string>): { key: string; reference: number }[] {
  return keyedChildren(s, parent)
    .map(({ key, variable }) => ({ key, reference: variable.reference }))
    .filter(({ key, reference }) => reference > 0 && expanded.has(key) && !s.children[key] && !s.loading.includes(key));
}

/** A row of the Locals section. */
export type LocalsRow =
  | { kind: "variable"; key: string; depth: number; variable: DebugVariable; expanded: boolean }
  /** "Load more" under `key` (its next page). */
  | { kind: "more"; key: string; depth: number; shown: number }
  | { kind: "loading"; key: string; depth: number };

/** The rows of the tree: each variable, then, when expanded, its children. */
export function localsRows(s: LocalsState, expanded: ReadonlySet<string>): LocalsRow[] {
  const rows: LocalsRow[] = [];
  const walk = (parent: string, depth: number) => {
    const children = s.children[parent];
    for (const { key, variable } of keyedChildren(s, parent)) {
      const open = variable.reference > 0 && expanded.has(key);
      rows.push({ kind: "variable", key, depth, variable, expanded: open });
      if (open) walk(key, depth + 1);
    }
    if (s.loading.includes(parent)) rows.push({ kind: "loading", key: parent, depth });
    else if (children?.more) rows.push({ kind: "more", key: parent, depth, shown: children.variables.length });
  };
  walk("", 0);
  return rows;
}

/** The i18n key of a value that cannot be shown. */
export function unavailableKey(u: DebugUnavailable): string {
  switch (u) {
    case "optimizedAway":
      return "debug.locals.optimizedAway";
    case "unreadableMemory":
      return "debug.locals.unreadableMemory";
    case "other":
      return "debug.locals.unavailable";
  }
}
