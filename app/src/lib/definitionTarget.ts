// Where "go to definition" leads once the index has ranked the candidates.
// Kept free of the app state so it can be tested alone.
import type { IndexDefinitions, IndexSymbol } from "./ipc";

/** What to do with the candidates: jump to one, or let the user pick. */
export type DefinitionTarget =
  | { kind: "jump"; symbol: IndexSymbol }
  | { kind: "pick"; candidates: IndexSymbol[] };

function samePath(a: string, b: string): boolean {
  const norm = (p: string) => p.replaceAll("\\", "/").toLowerCase();
  return norm(a) === norm(b);
}

/**
 * The target for a use at `line` (from 1) of `path` (absolute). As in Visual
 * Studio, a click on the definition itself (a method's body in the .cpp)
 * leads to its declaration (in the .h); with several declarations
 * (overloads) the user picks one.
 */
export function definitionTarget(
  found: IndexDefinitions,
  path: string,
  line: number,
): DefinitionTarget {
  const [top] = found.candidates;
  if (!found.decisive || !top)
    return { kind: "pick", candidates: found.candidates };
  if (top.isDefinition && top.line === line && samePath(top.absolute, path)) {
    const declarations = found.candidates.filter(
      (c) =>
        !c.isDefinition &&
        c.qualifiedName === top.qualifiedName &&
        c.kind === top.kind,
    );
    if (declarations.length === 1)
      return { kind: "jump", symbol: declarations[0] };
    if (declarations.length > 1)
      return { kind: "pick", candidates: declarations };
  }
  return { kind: "jump", symbol: top };
}
