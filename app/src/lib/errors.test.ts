import { describe, expect, it } from "vitest";
import { errorText, parseErrorKey } from "./errors";
import { en } from "../locales/en";
import { fr } from "../locales/fr";
import { pluralCategory } from "./i18n.svelte";

const known = (key: string) => key in en;
const frText = (key: string) => (fr as Record<string, string>)[key];

describe("errorText", () => {
  it("translates a backend error key", () => {
    expect(errorText("error.buildRunning", frText, known)).toBe("Une compilation est déjà en cours.");
    expect(errorText("error.debugNotPaused", frText, known)).toBe("Aucune session de débogage n'est en pause.");
  });

  it("keeps the untranslated detail after the message", () => {
    expect(errorText("error.cannotStart: C:\\UBT.exe: not found", frText, known)).toBe("Impossible de lancer : C:\\UBT.exe: not found");
  });

  it("shows any other error as it is", () => {
    expect(errorText("something broke", frText, known)).toBe("something broke");
    expect(errorText(new Error("boom"), frText, known)).toBe("boom");
    // A key the locales do not know: a bug report, shown raw.
    expect(errorText("error.neverHeardOf", frText, known)).toBe("error.neverHeardOf");
  });

  it("reads the key and the detail", () => {
    expect(parseErrorKey("error.binaryFile")).toEqual({ key: "error.binaryFile", detail: null });
    expect(parseErrorKey("error.breakpointFile: a: b")).toEqual({ key: "error.breakpointFile", detail: "a: b" });
    expect(parseErrorKey("the error.binaryFile")).toBeNull();
  });
});

describe("pluralCategory", () => {
  it("follows each language's rule", () => {
    expect(pluralCategory("en", 1)).toBe("one");
    expect(pluralCategory("en", 0)).toBe("other");
    expect(pluralCategory("en", 3)).toBe("other");
    expect(pluralCategory("fr", 0)).toBe("one");
    expect(pluralCategory("fr", 2)).toBe("other");
    // French "many" (1 000 000) falls back to the `other` form.
    expect(pluralCategory("fr", 1_000_000)).toBe("other");
  });
});
