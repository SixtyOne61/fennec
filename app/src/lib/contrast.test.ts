// WCAG AA (4.5:1) for text tokens on the surfaces they are used on, in both
// themes, read straight from app.css so the palette cannot drift.
import { describe, expect, it } from "vitest";
import css from "../app.css?raw";

type Tokens = Record<string, [string, string]>;

function tokens(text: string): Tokens {
  const out: Tokens = {};
  for (const m of text.matchAll(/--([\w-]+):\s*light-dark\((#[0-9a-f]{6}),\s*(#[0-9a-f]{6})\)/gi)) {
    out[m[1]] = [m[2], m[3]];
  }
  return out;
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const ALL_SURFACES = ["bg", "bg-elev", "bg-sunken", "bg-hover", "bg-active"];
const MAIN_SURFACES = ["bg", "bg-elev", "bg-sunken"];

/** [foreground, backgrounds] pairs that must reach 4.5:1. */
const RULES: [string, string[]][] = [
  ["text", [...ALL_SURFACES, "accent-soft", "crash-soft"]],
  ["text-muted", ALL_SURFACES],
  ["text-faint", MAIN_SURFACES],
  ["accent", MAIN_SURFACES],
  ["ok", MAIN_SURFACES],
  ["warn", [...MAIN_SURFACES, "warn-soft"]],
  ["err", MAIN_SURFACES],
  ["crash", [...MAIN_SURFACES, "crash-soft"]],
  ["info", MAIN_SURFACES],
  ["on-accent", ["accent"]],
  ["on-strong", ["err", "crash"]],
  ["cm-keyword", ["bg-elev"]],
  ["cm-string", ["bg-elev"]],
  ["cm-number", ["bg-elev"]],
  ["cm-type", ["bg-elev"]],
  ["cm-function", ["bg-elev"]],
  ["cm-meta", ["bg-elev"]],
];

/** The base `:root` block, then each `[data-accent]` block applied over it. */
const base = tokens(css.slice(0, css.indexOf(":root[data-accent")));
const accents: [string, Tokens][] = [["blue", base]];
for (const m of css.matchAll(/:root\[data-accent="(\w+)"\]\s*\{([^}]*)\}/g)) {
  accents.push([m[1], { ...base, ...tokens(m[2]) }]);
}

/** Accent pairs checked for every variant. */
const ACCENT_RULES: [string, string[]][] = [
  ["accent", MAIN_SURFACES],
  ["on-accent", ["accent"]],
  ["text", ["accent-soft"]],
];

describe("palette contrast", () => {
  const t = base;

  it("reads the tokens", () => {
    expect(Object.keys(t).length).toBeGreaterThan(20);
  });

  for (const [scheme, i] of [["light", 0], ["dark", 1]] as const) {
    for (const [fg, bgs] of RULES) {
      for (const bg of bgs) {
        it(`${scheme}: --${fg} on --${bg}`, () => {
          expect(t[fg], fg).toBeDefined();
          expect(t[bg], bg).toBeDefined();
          expect(contrast(t[fg][i], t[bg][i])).toBeGreaterThanOrEqual(4.5);
        });
      }
    }
  }
});

describe("accent variants", () => {
  it("finds the variants", () => {
    expect(accents.map(([n]) => n)).toEqual(["blue", "teal", "indigo", "klein"]);
  });

  for (const [name, t] of accents) {
    for (const [scheme, i] of [["light", 0], ["dark", 1]] as const) {
      for (const [fg, bgs] of ACCENT_RULES) {
        for (const bg of bgs) {
          it(`${name} ${scheme}: --${fg} on --${bg}`, () => {
            expect(contrast(t[fg][i], t[bg][i])).toBeGreaterThanOrEqual(4.5);
          });
        }
      }
    }
  }
});
