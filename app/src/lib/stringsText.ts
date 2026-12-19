/**
 * Strings grid, Text column: a word diff of the original and the result, turned into display
 * pieces (`\n` escapes become a line-break mark, `<EMn>` tags become emphasis), plus the
 * one-line excerpt that starts near the first change when it sits far into a long text.
 * Pure; the grid and the expanded row render the pieces as text nodes (never HTML from strings).
 * Unit-tested in tests/stringstext.test.ts.
 */

export type Op = 'same' | 'add' | 'del';
export interface Seg {
  t: string;
  op: Op;
}
/** One run of display text. `nl`: a `\n` escape (drawn as ↵, a real break in block mode). */
export interface Piece {
  t: string;
  op: Op;
  em: number | null;
  nl: boolean;
  hit: boolean;
}

/** Tokens: `\n` escapes, EM tags, runs of spaces, words, and any single other character. */
export function tokens(s: string): string[] {
  return s.match(/\\n|<\/?EM\d>|\s+|[^\s\\<]+|[\\<]/g) ?? [];
}

/** Above this many cells the middle of a diff is shown as one replace (keeps it fast). */
const MAX_CELLS = 60_000;

/**
 * Word diff of `a` (original) and `b` (result). `before` holds the original's tokens (same or
 * del), `after` the result's (same or add). Common head and tail are trimmed before the LCS.
 */
export function wordDiff(a: string, b: string): { before: Seg[]; after: Seg[] } {
  const x = tokens(a);
  const y = tokens(b);
  let p = 0;
  while (p < x.length && p < y.length && x[p] === y[p]) p++;
  let s = 0;
  while (s < x.length - p && s < y.length - p && x[x.length - 1 - s] === y[y.length - 1 - s]) s++;
  const xm = x.slice(p, x.length - s);
  const ym = y.slice(p, y.length - s);
  const before: Seg[] = [];
  const after: Seg[] = [];
  const push = (out: Seg[], t: string, op: Op) => {
    const last = out.at(-1);
    if (last && last.op === op) last.t += t;
    else out.push({ t, op });
  };
  for (const t of x.slice(0, p)) {
    push(before, t, 'same');
    push(after, t, 'same');
  }
  if (xm.length * ym.length > MAX_CELLS || !xm.length || !ym.length) {
    for (const t of xm) push(before, t, 'del');
    for (const t of ym) push(after, t, 'add');
  } else {
    const m = xm.length;
    const n = ym.length;
    const dp: Uint16Array[] = Array.from({ length: m + 1 }, () => new Uint16Array(n + 1));
    for (let i = m - 1; i >= 0; i--) for (let j = n - 1; j >= 0; j--) dp[i]![j] = xm[i] === ym[j] ? dp[i + 1]![j + 1]! + 1 : Math.max(dp[i + 1]![j]!, dp[i]![j + 1]!);
    let i = 0;
    let j = 0;
    while (i < m && j < n) {
      if (xm[i] === ym[j]) {
        push(before, xm[i]!, 'same');
        push(after, ym[j]!, 'same');
        i++;
        j++;
      } else if (dp[i + 1]![j]! >= dp[i]![j + 1]!) push(before, xm[i++]!, 'del');
      else push(after, ym[j++]!, 'add');
    }
    while (i < m) push(before, xm[i++]!, 'del');
    while (j < n) push(after, ym[j++]!, 'add');
  }
  for (const t of x.slice(x.length - s)) {
    push(before, t, 'same');
    push(after, t, 'same');
  }
  return { before: absorb(before), after: absorb(after) };
}

/** A lone run of spaces between two changes joins them, so "a b" → "c d" reads as one change. */
function absorb(segs: Seg[]): Seg[] {
  const out: Seg[] = [];
  for (let k = 0; k < segs.length; k++) {
    const g = segs[k]!;
    const prev = out.at(-1);
    const next = segs[k + 1];
    if (g.op === 'same' && /^\s+$/.test(g.t) && prev && next && prev.op !== 'same' && next.op === prev.op) {
      prev.t += g.t + next.t;
      k++;
      continue;
    }
    if (prev && prev.op === g.op) prev.t += g.t;
    else out.push({ ...g });
  }
  return out;
}

/** Segments to display pieces: tags removed (emphasis carried across segments), `\n` split out. */
export function toPieces(segs: Seg[]): Piece[] {
  const out: Piece[] = [];
  let em: number | null = null;
  const add = (t: string, op: Op, nl: boolean) => {
    const last = out.at(-1);
    if (!nl && last && !last.nl && last.op === op && last.em === em && !last.hit) last.t += t;
    else out.push({ t, op, em, nl, hit: false });
  };
  for (const g of segs) {
    for (const t of g.t.split(/(\\n|<\/?EM\d>)/)) {
      if (!t) continue;
      if (t === '\\n') add('↵', g.op, true);
      else if (/^<EM\d>$/.test(t)) em = Number(t[3]);
      else if (/^<\/EM\d>$/.test(t)) em = null;
      else add(t, g.op, false);
    }
  }
  return out;
}

/** Plain length of pieces (a line break counts as one). */
export const plainLength = (ps: Piece[]) => ps.reduce((a, p) => a + p.t.length, 0);

/** Mark case-insensitive hits of `needle` (split pieces at hit edges). Line breaks are never hits. */
export function markHits(ps: Piece[], needle: string): Piece[] {
  const q = needle.trim().toLowerCase();
  if (!q) return ps;
  const plain = ps.map((p) => (p.nl ? '\u0000' : p.t)).join('').toLowerCase();
  const ranges: [number, number][] = [];
  for (let at = plain.indexOf(q); at >= 0 && ranges.length < 50; at = plain.indexOf(q, at + q.length)) ranges.push([at, at + q.length]);
  if (!ranges.length) return ps;
  const out: Piece[] = [];
  let pos = 0;
  for (const p of ps) {
    const end = pos + p.t.length;
    if (p.nl) {
      out.push(p);
      pos = end;
      continue;
    }
    let cut = pos;
    for (const [a, b] of ranges) {
      if (b <= cut || a >= end) continue;
      const lo = Math.max(a, cut);
      const hi = Math.min(b, end);
      if (lo > cut) out.push({ ...p, t: p.t.slice(cut - pos, lo - pos) });
      out.push({ ...p, t: p.t.slice(lo - pos, hi - pos), hit: true });
      cut = hi;
    }
    if (cut < end) out.push({ ...p, t: p.t.slice(cut - pos) });
    pos = end;
  }
  return out;
}

/** Pieces from plain offset `from` on. */
export function sliceFrom(ps: Piece[], from: number): Piece[] {
  if (from <= 0) return ps;
  const out: Piece[] = [];
  let pos = 0;
  for (const p of ps) {
    const end = pos + p.t.length;
    if (end > from) out.push(pos >= from ? p : { ...p, t: p.t.slice(from - pos) });
    pos = end;
  }
  return out;
}

/** Plain offset of the first changed piece, or -1. */
export function firstChange(ps: Piece[]): number {
  let pos = 0;
  for (const p of ps) {
    if (p.op !== 'same') return pos;
    pos += p.t.length;
  }
  return -1;
}

/**
 * Where a one-line excerpt starts so the first change shows in a column about `cols`
 * characters wide: 0 when it already fits, else a word start about 24 characters before it.
 * `plain` is the shown text of the result (pieces joined), `at` the first change in it.
 */
export function excerptStart(plain: string, at: number, cols: number): number {
  if (at < 0 || at + 12 <= cols) return 0;
  let s = at - 24;
  if (s <= 0) return 0;
  const sp = plain.lastIndexOf(' ', s);
  if (sp > 0) s = sp + 1;
  return Math.max(0, Math.min(s, at));
}

export interface TextLines {
  /** Whether the WAS line exists (the result differs from the original). */
  changed: boolean;
  /** Whether the shown lines start part way in (draw a leading …). */
  cut: boolean;
  now: Piece[];
  was: Piece[];
}

/**
 * The Text cell: the result with additions marked and, when it differs, the original with
 * removals marked. Both lines start at the same offset when the change sits past `cols`
 * characters (their common head is the same text, so the change lines up).
 */
export function textLines(original: string, result: string, opts: { cols?: number; search?: string; excerpt?: boolean } = {}): TextLines {
  const { cols = 70, search = '', excerpt = true } = opts;
  if (original === result) {
    return { changed: false, cut: false, now: markHits(toPieces([{ t: result, op: 'same' }]), search), was: [] };
  }
  const d = wordDiff(original, result);
  const now = toPieces(d.after);
  const was = toPieces(d.before);
  let from = 0;
  if (excerpt) {
    const a = firstChange(now);
    const b = firstChange(was);
    const at = a < 0 ? b : b < 0 ? a : Math.min(a, b);
    from = excerptStart(now.map((p) => p.t).join(''), at, cols);
  }
  return {
    changed: true,
    cut: from > 0,
    now: markHits(sliceFrom(now, from), search),
    was: markHits(sliceFrom(was, from), search),
  };
}
