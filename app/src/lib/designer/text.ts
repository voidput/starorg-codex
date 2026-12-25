/**
 * Plain text for every free-text field the panel designer reads (panel names, labels, `text`,
 * units, map words, look names, rule words): one cleaner, one list of what goes. Pure; node
 * tests (tests/designerpanel.test.ts).
 *
 * In order: a bounded prefix only (a 10 MB name costs no more than a short one); lone surrogates
 * removed; NFKC (fullwidth and compatibility forms folded); then removed: C0, DEL, C1, every
 * format character (`\p{Cf}`: direction marks, embeddings, overrides and isolates, zero-width
 * characters, the BOM, U+00AD, U+180E, U+2060-206F, the tag block), line and paragraph
 * separators, and the invisible fillers U+034F, U+115F, U+1160, U+3164, U+FFA0, U+2800, the
 * variation selectors U+FE00-FE0F and the whole tag block U+E0000-E007F; runs of combining marks
 * cut to 2; white space collapsed and trimmed; at most `max` code points (never half a pair).
 */

function hex(n: number): string {
  return n > 0xffff ? `\\u{${n.toString(16)}}` : `\\u${n.toString(16).padStart(4, '0')}`;
}

/** Ranges removed besides `\p{Cf}`, as numbers so no invisible character sits in this file. */
export const STRIP_RANGES: readonly (readonly [number, number])[] = [
  [0x00, 0x1f],
  [0x7f, 0x9f],
  [0xad, 0xad],
  [0x34f, 0x34f],
  [0x61c, 0x61c],
  [0x115f, 0x1160],
  [0x180e, 0x180e],
  [0x200b, 0x200f],
  [0x2028, 0x2029],
  [0x202a, 0x202e],
  [0x2060, 0x206f],
  [0x2800, 0x2800],
  [0x3164, 0x3164],
  [0xfe00, 0xfe0f],
  [0xfeff, 0xfeff],
  [0xffa0, 0xffa0],
  [0xe0000, 0xe007f],
];

/** Everything removed (global, unicode). */
export const STRIP = new RegExp(`[\\p{Cf}${STRIP_RANGES.map(([a, b]) => (a === b ? hex(a) : `${hex(a)}-${hex(b)}`)).join('')}]`, 'gu');
const LONE = /[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/g;
/** A third combining mark in a row and those after it. */
const MARKS = /(\p{M}{2})\p{M}+/gu;

/** Plain text, at most `max` code points; null when nothing is left (or the input is not text). */
export function cleanText(v: unknown, max: number): { text: string; cut: boolean } | null {
  if (typeof v !== 'string') return null;
  const head = v.length > max * 8 + 64;
  const s = v
    .slice(0, max * 8 + 64)
    .replace(LONE, '')
    .normalize('NFKC')
    .replace(STRIP, ' ')
    .replace(MARKS, '$1')
    .replace(/\s+/g, ' ')
    .trim();
  if (!s) return null;
  const chars = Array.from(s);
  const cut = chars.length > max || head;
  const text = cut ? chars.slice(0, max).join('').trim() : s;
  return text ? { text, cut } : null;
}

/** Whether a text is already clean (the cleaner would give it back unchanged). */
export function isCleanText(v: unknown, max: number): v is string {
  return typeof v === 'string' && cleanText(v, max)?.text === v;
}
