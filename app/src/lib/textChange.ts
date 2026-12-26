// The part of a text that changed, so that a file read again from the disk
// keeps the cursor, the selection and the scroll of the view that shows it.

export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

/** CodeMirror counts one character per line end. */
export function unixLines(text: string): string {
  return text.replace(/\r\n?/g, "\n");
}

/** What to replace in `before` to get `after`; `null` when they are the same. */
export function textChange(before: string, after: string): TextChange | null {
  if (before === after) return null;
  const max = Math.min(before.length, after.length);
  let start = 0;
  while (start < max && before.charCodeAt(start) === after.charCodeAt(start)) start++;
  let end = 0;
  while (end < max - start && before.charCodeAt(before.length - 1 - end) === after.charCodeAt(after.length - 1 - end)) end++;
  return { from: start, to: before.length - end, insert: after.slice(start, after.length - end) };
}
