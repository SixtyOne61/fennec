import { describe, expect, it } from "vitest";
import { definitionTarget } from "./definitionTarget";
import type { IndexSymbol } from "./ipc";

function sym(
  absolute: string,
  line: number,
  isDefinition: boolean,
  qualifiedName = "AHero::Jump",
): IndexSymbol {
  return {
    path: absolute,
    absolute,
    name: qualifiedName.split("::").pop() ?? qualifiedName,
    qualifiedName,
    kind: "method",
    container: "AHero",
    line,
    column: 0,
    isDefinition,
    engine: false,
  } as IndexSymbol;
}

const body = sym("C:/P/Hero.cpp", 12, true);
const decl = sym("C:/P/Hero.h", 8, false);

describe("definitionTarget", () => {
  it("jumps to the first candidate when it is decisive", () => {
    const found = { candidates: [body, decl], decisive: true };
    expect(definitionTarget(found, "C:/P/Hero.h", 8)).toEqual({
      kind: "jump",
      symbol: body,
    });
  });

  it("leads from a body to its declaration", () => {
    const found = { candidates: [body, decl], decisive: true };
    expect(definitionTarget(found, "c:\\p\\Hero.cpp", 12)).toEqual({
      kind: "jump",
      symbol: decl,
    });
  });

  it("stays on the body when there is no declaration", () => {
    const found = { candidates: [body], decisive: true };
    expect(definitionTarget(found, "C:/P/Hero.cpp", 12)).toEqual({
      kind: "jump",
      symbol: body,
    });
  });

  it("lets the user pick among overloaded declarations", () => {
    const other = sym("C:/P/Hero.h", 9, false);
    const found = { candidates: [body, decl, other], decisive: true };
    expect(definitionTarget(found, "C:/P/Hero.cpp", 12)).toEqual({
      kind: "pick",
      candidates: [decl, other],
    });
  });

  it("goes to the body from a call elsewhere in the same file", () => {
    const found = { candidates: [body, decl], decisive: true };
    expect(definitionTarget(found, "C:/P/Hero.cpp", 30)).toEqual({
      kind: "jump",
      symbol: body,
    });
  });

  it("asks when the index cannot choose", () => {
    const found = { candidates: [body, decl], decisive: false };
    expect(definitionTarget(found, "C:/P/Other.cpp", 3)).toEqual({
      kind: "pick",
      candidates: [body, decl],
    });
  });
});
