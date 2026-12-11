import { en, type Key } from "../locales/en";
import { fr } from "../locales/fr";
import { errorText } from "./errors";

const dictionaries: Record<"en" | "fr", Record<Key, string>> = { en, fr };

let current = $state<"en" | "fr">("en");

/** `auto` follows the OS (navigator) language. */
export function setLanguage(pref: string) {
  const lang = pref === "auto" ? navigator.language.slice(0, 2).toLowerCase() : pref;
  current = lang === "fr" ? "fr" : "en";
  document.documentElement.lang = current;
}

export function language() {
  return current;
}

/** Translates `key`, filling `{name}` placeholders. Unknown keys come back as-is. */
export function t(key: string, vars: Record<string, string | number> = {}): string {
  const dict = dictionaries[current] as Record<string, string>;
  const s = dict[key] ?? (en as Record<string, string>)[key] ?? key;
  return s.replace(/\{(\w+)\}/g, (_, name: string) => (name in vars ? String(vars[name]) : `{${name}}`));
}

/**
 * `{base}.one` or `{base}.other` for `count` in the current language (French
 * counts 0 and 1 as one), filled with `{count}` and `vars`.
 */
export function plural(base: string, count: number, vars: Record<string, string | number> = {}): string {
  return t(`${base}.${pluralCategory(current, count)}`, { count, ...vars });
}

/** `one` or `other` (the categories the locales give) for `count` in `lang`. */
export function pluralCategory(lang: string, count: number): "one" | "other" {
  return new Intl.PluralRules(lang).select(count) === "one" ? "one" : "other";
}

/** Whether `key` has a translation. */
export function hasTranslation(key: string): boolean {
  return key in en;
}

/** A backend error for the user: its `error.*` key translated, any other text as it is (`errors.ts`). */
export function errorMessage(e: unknown): string {
  return errorText(e, (key) => t(key), hasTranslation);
}
