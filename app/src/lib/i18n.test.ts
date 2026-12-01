import { describe, expect, it } from "vitest";
import { en } from "../locales/en";
import { fr } from "../locales/fr";

describe("locales", () => {
  it("fr has exactly the keys of en", () => {
    expect(Object.keys(fr).sort()).toEqual(Object.keys(en).sort());
  });

  it("placeholders match between languages", () => {
    const vars = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();
    for (const k of Object.keys(en) as (keyof typeof en)[]) {
      expect(vars(fr[k]), k).toEqual(vars(en[k]));
    }
  });
});
