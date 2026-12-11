// Errors of the backend commands, translated. The commands the user reaches
// in normal use answer with a stable key (`error.*`, `src-tauri/src/errors.rs`),
// optionally followed by `": "` and an untranslated detail (a path, an OS
// message). Any other error is shown as it is: it is a bug report, not a
// message.

const KEYED = /^(error\.[A-Za-z0-9]+)(?:: ([\s\S]*))?$/;

/** The key and detail of a keyed error, or `null` for plain text. */
export function parseErrorKey(text: string): { key: string; detail: string | null } | null {
  const m = KEYED.exec(text);
  return m ? { key: m[1], detail: m[2] ?? null } : null;
}

/**
 * The text of the error `e` for the user: a known key through `translate`
 * (its detail after a colon), anything else as it is. `known` says whether a
 * key has a translation (an unknown one stays raw too).
 */
export function errorText(e: unknown, translate: (key: string) => string, known: (key: string) => boolean): string {
  const text = e instanceof Error ? e.message : String(e);
  const parsed = parseErrorKey(text);
  if (!parsed || !known(parsed.key)) return text;
  const message = translate(parsed.key);
  return parsed.detail ? `${message} ${parsed.detail}` : message;
}
