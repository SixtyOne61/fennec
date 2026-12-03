import { describe, expect, it } from "vitest";
import { identifierAt, includeAt, isCSharp } from "./codeText";

/** The identifier under the `|` of `text`. */
function at(text: string) {
  const column = text.indexOf("|");
  return identifierAt(text.replace("|", ""), column);
}

describe("identifierAt", () => {
  it("finds the identifier around the cursor", () => {
    expect(at("  Jump|();")).toEqual({ name: "Jump", qualifier: "" });
    expect(at("  |Jump();")).toEqual({ name: "Jump", qualifier: "" });
    expect(at("  Ju|mp();")).toEqual({ name: "Jump", qualifier: "" });
    expect(at("my_value_2|;")).toEqual({ name: "my_value_2", qualifier: "" });
  });

  it("reads the scope written before the name", () => {
    expect(at("AHero::Ju|mp()")).toEqual({ name: "Jump", qualifier: "AHero" });
    expect(at("Game::AHero::Jump|()")).toEqual({ name: "Jump", qualifier: "Game::AHero" });
    expect(at("Game :: AHero :: Jump|()")).toEqual({ name: "Jump", qualifier: "Game::AHero" });
    expect(at("TBox<int>::Ge|t()")).toEqual({ name: "Get", qualifier: "TBox" });
  });

  it("has no scope on the scope itself", () => {
    expect(at("AHe|ro::Jump()")).toEqual({ name: "AHero", qualifier: "" });
    expect(at("Game::AHe|ro::Jump()")).toEqual({ name: "AHero", qualifier: "Game" });
  });

  it("ignores member access and a global scope", () => {
    expect(at("hero->Jump|()")).toEqual({ name: "Jump", qualifier: "" });
    expect(at("hero.Jump|()")).toEqual({ name: "Jump", qualifier: "" });
    expect(at("::Jump|()")).toEqual({ name: "Jump", qualifier: "" });
  });

  it("gives nothing on whitespace, punctuation and numbers", () => {
    expect(at("a = |  b")).toBeNull();
    expect(at("f(|)")).toBeNull();
    expect(at("x = 42|;")).toBeNull();
    expect(at("0x1F|")).toBeNull();
    expect(identifierAt("", 0)).toBeNull();
  });

  it("clamps a column past the end of the line", () => {
    expect(identifierAt("Jump", 99)).toEqual({ name: "Jump", qualifier: "" });
  });

  it("accepts accented text around identifiers", () => {
    expect(at("// Côté: Jump|();")).toEqual({ name: "Jump", qualifier: "" });
  });
});

describe("includeAt", () => {
  it("reads quoted and angle includes", () => {
    expect(includeAt('#include "GAS/Attributes/CB_AttributeSet.h"')).toBe("GAS/Attributes/CB_AttributeSet.h");
    expect(includeAt("#include <vector>")).toBe("vector");
    expect(includeAt('  #  include   "A.h"  // comment')).toBe("A.h");
  });

  it("is not fooled by other lines", () => {
    expect(includeAt('// #include "A.h"')).toBeNull();
    expect(includeAt('const char* s = "#include \\"A.h\\"";')).toBeNull();
    expect(includeAt("#include MACRO")).toBeNull();
    expect(includeAt("#pragma once")).toBeNull();
    expect(includeAt("")).toBeNull();
  });
});

describe("identifierAt in C#", () => {
  const cs = (text: string) => identifierAt(text.replace("|", ""), text.indexOf("|"), true);

  it("reads a scope written with dots", () => {
    expect(cs("Invoice.Tot|al")).toEqual({ name: "Total", qualifier: "Invoice" });
    expect(cs("Acme.Billing.Invoice.Pa|y()")).toEqual({ name: "Pay", qualifier: "Acme.Billing.Invoice" });
    expect(cs("Acme . Billing . Inv|oice")).toEqual({ name: "Invoice", qualifier: "Acme.Billing" });
    expect(cs("List<int>.Em|pty")).toEqual({ name: "Empty", qualifier: "List" });
  });

  it("has no scope on the first word, after a call or on a lone name", () => {
    expect(cs("Inv|oice.Total")).toEqual({ name: "Invoice", qualifier: "" });
    expect(cs("Make().Tot|al")).toEqual({ name: "Total", qualifier: "" });
    expect(cs("var x = Tot|al;")).toEqual({ name: "Total", qualifier: "" });
  });

  it("does not read `::` as a scope", () => {
    expect(cs("global::System.Console.Write|Line()")).toEqual({ name: "WriteLine", qualifier: "System.Console" });
  });

  it("knows a C# file by its extension", () => {
    expect(isCSharp("C:\Game\Source\Game.Build.cs")).toBe(true);
    expect(isCSharp("Tools/Util.CS")).toBe(true);
    expect(isCSharp("Hero.cpp")).toBe(false);
    expect(isCSharp("notes.csv")).toBe(false);
  });
});
