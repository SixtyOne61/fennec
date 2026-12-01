import { en, type Key } from "../locales/en";
import { fr } from "../locales/fr";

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
