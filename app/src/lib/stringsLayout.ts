/**
 * Strings grid, row geometry. Rows have two heights: one line (32 px) or two (44 px: the key
 * under the name, or the WAS line under a changed text), plus one expanded row of measured
 * height. Rows arrive in pages of `pageSize`; a row not loaded yet gets an estimated height
 * from the share of changed rows, so the scrollbar is close from the start, and the grid keeps
 * its first visible row in place when a page arrives and replaces estimates with real heights
 * (`anchorTop`). Prefix sums per page keep a lookup O(log pages + log pageSize) for 90k rows.
 * Pure; unit-tested in tests/stringslayout.test.ts.
 */
import type { FacetCount, StringRow, StringSource } from './contract/types';

export const ROW_ONE = 32;
export const ROW_TWO = 44;

/** The WAS line shows: the text differs from the original. */
export const isChanged = (r: Pick<StringRow, 'original' | 'result'>) => r.original !== r.result;

export function rowHeight(r: Pick<StringRow, 'original' | 'result'>, showKeys: boolean, showOriginal: boolean): number {
  return showKeys || (showOriginal && isChanged(r)) ? ROW_TWO : ROW_ONE;
}

/**
 * Height to assume for a row not loaded yet: exact when every row has the same height (keys
 * on, originals off, or only changed / only unmodified rows can match), else the mean from
 * the source facets of the current filters.
 */
export function estimateHeight(showKeys: boolean, showOriginal: boolean, facets: FacetCount[], sources: StringSource[], changedOnly: boolean): number {
  if (showKeys) return ROW_TWO;
  if (!showOriginal) return ROW_ONE;
  if (changedOnly) return ROW_TWO;
  const pick = sources.length ? facets.filter((f) => sources.includes(f.id as StringSource)) : facets;
  const all = pick.reduce((a, f) => a + f.count, 0);
  if (!all) return sources.length && !sources.includes('unmodified') ? ROW_TWO : ROW_ONE;
  const changed = pick.filter((f) => f.id !== 'unmodified').reduce((a, f) => a + f.count, 0);
  return ROW_ONE + ((ROW_TWO - ROW_ONE) * changed) / all;
}

export interface Layout {
  total: number;
  /** Height of all rows. */
  height: number;
  top(i: number): number;
  rowH(i: number): number;
  /** The row at offset `y` (clamped to the list). */
  indexAt(y: number): number;
}

/**
 * Build the layout. `heights(p)` gives the real heights of loaded page `p` (or null); `est`
 * is used for the rest. `extra` adds height under one row (the expanded one).
 */
export function buildLayout(
  total: number,
  pageSize: number,
  est: number,
  heights: (p: number) => ArrayLike<number> | null,
  extra: { index: number; h: number } | null = null,
): Layout {
  const pagesN = Math.ceil(Math.max(0, total) / pageSize);
  const pageTop = new Float64Array(pagesN + 1);
  /** Per loaded page: prefix sums of its rows (length rows + 1). */
  const pre = new Map<number, Float64Array>();
  for (let p = 0; p < pagesN; p++) {
    const n = Math.min(pageSize, total - p * pageSize);
    const hs = heights(p);
    let h: number;
    if (hs && hs.length >= n) {
      const ps = new Float64Array(n + 1);
      for (let k = 0; k < n; k++) ps[k + 1] = ps[k]! + hs[k]! + (extra && extra.index === p * pageSize + k ? extra.h : 0);
      pre.set(p, ps);
      h = ps[n]!;
    } else {
      h = n * est;
      if (extra && extra.index >= p * pageSize && extra.index < p * pageSize + n) {
        // An expanded row needs its page loaded; count it anyway so heights stay consistent.
        const ps = new Float64Array(n + 1);
        for (let k = 0; k < n; k++) ps[k + 1] = ps[k]! + est + (extra.index === p * pageSize + k ? extra.h : 0);
        pre.set(p, ps);
        h = ps[n]!;
      }
    }
    pageTop[p + 1] = pageTop[p]! + h;
  }
  const height = pageTop[pagesN]!;
  const inPage = (i: number) => {
    const p = Math.floor(i / pageSize);
    return { p, k: i - p * pageSize };
  };
  const top = (i: number) => {
    if (i <= 0) return 0;
    if (i >= total) return height;
    const { p, k } = inPage(i);
    const ps = pre.get(p);
    return pageTop[p]! + (ps ? ps[k]! : k * est);
  };
  const rowH = (i: number) => (i < 0 || i >= total ? 0 : top(i + 1) - top(i));
  const indexAt = (y: number) => {
    if (total <= 0) return 0;
    if (y <= 0) return 0;
    if (y >= height) return total - 1;
    // Page: last p with pageTop[p] <= y.
    let lo = 0;
    let hi = pagesN - 1;
    while (lo < hi) {
      const m = (lo + hi + 1) >> 1;
      if (pageTop[m]! <= y) lo = m;
      else hi = m - 1;
    }
    const p = lo;
    const n = Math.min(pageSize, total - p * pageSize);
    const off = y - pageTop[p]!;
    const ps = pre.get(p);
    let k: number;
    if (!ps) k = Math.min(n - 1, Math.floor(off / est));
    else {
      let a = 0;
      let b = n - 1;
      while (a < b) {
        const m = (a + b + 1) >> 1;
        if (ps[m]! <= off) a = m;
        else b = m - 1;
      }
      k = a;
    }
    return p * pageSize + k;
  };
  return { total, height, top, rowH, indexAt };
}

/**
 * Scroll position in `next` that keeps the row at the top of the view where it was in `prev`
 * (and the same distance into it, capped to its new height).
 */
export function anchorTop(prev: Layout, next: Layout, scrollTop: number): number {
  if (scrollTop <= 0 || prev.total === 0 || next.total === 0) return Math.max(0, Math.min(scrollTop, next.height));
  const i = Math.min(prev.indexAt(scrollTop), next.total - 1);
  const into = scrollTop - prev.top(i);
  return next.top(i) + Math.min(into, next.rowH(i));
}

/** The scroll position that brings row `i` into view, or null when it already is. */
export function revealRow(l: Layout, i: number, scrollTop: number, viewH: number): number | null {
  if (i < 0 || i >= l.total) return null;
  const t = l.top(i);
  const b = t + l.rowH(i);
  if (t < scrollTop) return t;
  if (b > scrollTop + viewH) return Math.max(0, Math.min(t, b - viewH));
  return null;
}
