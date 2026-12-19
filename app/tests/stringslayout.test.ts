// Strings grid row geometry with two row heights and paged rows. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { anchorTop, buildLayout, estimateHeight, revealRow, rowHeight, ROW_ONE, ROW_TWO } from '../src/lib/stringsLayout.ts';

const same = { original: 'a', result: 'a' };
const diff = { original: 'a', result: 'b' };

test('row height: keys or a WAS line make two lines', () => {
  assert.equal(rowHeight(same, false, true), ROW_ONE);
  assert.equal(rowHeight(diff, false, true), ROW_TWO);
  assert.equal(rowHeight(diff, false, false), ROW_ONE);
  assert.equal(rowHeight(same, true, false), ROW_TWO);
});

test('estimate from the source facets of the current filters', () => {
  const f = [
    { id: 'unmodified', count: 75 },
    { id: 'enhanced', count: 20 },
    { id: 'edited', count: 5 },
  ];
  assert.equal(estimateHeight(true, true, f, [], false), ROW_TWO);
  assert.equal(estimateHeight(false, false, f, [], false), ROW_ONE);
  assert.equal(estimateHeight(false, true, f, [], true), ROW_TWO);
  assert.equal(estimateHeight(false, true, f, [], false), ROW_ONE + (ROW_TWO - ROW_ONE) * 0.25);
  assert.equal(estimateHeight(false, true, f, ['enhanced'], false), ROW_TWO);
  assert.equal(estimateHeight(false, true, f, ['unmodified'], false), ROW_ONE);
  assert.equal(estimateHeight(false, true, [], [], false), ROW_ONE);
});

/** Page heights: rows whose index is a multiple of 3 are two lines. */
const real = (pageSize: number, total: number) => (p: number) =>
  Array.from({ length: Math.min(pageSize, total - p * pageSize) }, (_, k) => ((p * pageSize + k) % 3 === 0 ? ROW_TWO : ROW_ONE));

test('tops, heights and lookups agree across loaded and estimated pages', () => {
  const total = 1050;
  const all = real(100, total);
  const loaded = new Set([0, 3, 10]);
  const l = buildLayout(total, 100, 36, (p) => (loaded.has(p) ? all(p) : null));
  assert.equal(l.top(0), 0);
  assert.equal(l.rowH(0), ROW_TWO);
  assert.equal(l.rowH(1), ROW_ONE);
  assert.equal(l.rowH(150), 36);
  assert.equal(l.top(100), 34 * ROW_TWO + 66 * ROW_ONE);
  // The last page has 50 rows and is loaded.
  assert.equal(l.height - l.top(1000), all(10).reduce((a, b) => a + b, 0));
  for (const i of [0, 1, 2, 99, 100, 101, 250, 301, 399, 400, 999, 1000, 1049]) {
    assert.equal(l.indexAt(l.top(i)), i, `row ${i}`);
    assert.equal(l.indexAt(l.top(i) + l.rowH(i) - 0.5), i, `end of row ${i}`);
  }
  assert.equal(l.indexAt(-5), 0);
  assert.equal(l.indexAt(l.height + 10), total - 1);
});

test('an expanded row adds its height under it only', () => {
  const all = real(50, 200);
  const a = buildLayout(200, 50, ROW_ONE, all);
  const b = buildLayout(200, 50, ROW_ONE, all, { index: 60, h: 120 });
  assert.equal(b.rowH(60), a.rowH(60) + 120);
  assert.equal(b.top(60), a.top(60));
  assert.equal(b.top(61), a.top(61) + 120);
  assert.equal(b.height, a.height + 120);
  assert.equal(b.indexAt(b.top(60) + 100), 60);
});

test('a page arriving keeps the first visible row where it was', () => {
  const total = 2000;
  const all = real(200, total);
  const before = buildLayout(total, 200, 36, (p) => (p === 0 ? all(p) : null));
  // The view starts 10 px into row 950 (page 4, not loaded yet).
  const scroll = before.top(950) + 10;
  const after = buildLayout(total, 200, 36, (p) => (p === 0 || p === 4 ? all(p) : null));
  const next = anchorTop(before, after, scroll);
  assert.equal(after.indexAt(next), 950);
  assert.equal(next - after.top(950), 10);
  // Keys switched on: every row two lines, the same row stays on top.
  const keys = buildLayout(total, 200, ROW_TWO, () => null);
  const k = anchorTop(after, keys, next);
  assert.equal(keys.indexAt(k), 950);
  // Top and empty lists.
  assert.equal(anchorTop(before, after, 0), 0);
  assert.equal(anchorTop(before, buildLayout(0, 200, 36, () => null), 500), 0);
});

test('reveal brings a row into view and leaves a visible one alone', () => {
  const l = buildLayout(100, 50, ROW_ONE, real(50, 100));
  assert.equal(revealRow(l, 0, 0, 300), null);
  assert.equal(revealRow(l, 30, 0, 300), l.top(31) - 300);
  assert.equal(revealRow(l, 2, 200, 300), l.top(2));
  assert.equal(revealRow(l, 200, 0, 300), null);
});
