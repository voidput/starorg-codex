// The cockpit page grid's pure engine (lib/cockpit/grid.ts;
// docs/plans/specs/telemetry-interactive-cockpit.md 4.2).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FIT_ROWS, GRID_COLS, GRID_MAX_ITEMS, clampToRange, collides, compact, firstFree, move, reflow, resize, type GridItem, type GridOpts } from '../src/lib/cockpit/grid.ts';

const it = (p: string, x: number, y: number, w: number, h: number): GridItem => ({ p, x, y, w, h });
const FIT: GridOpts = { fit: 'height' };
const SCROLL: GridOpts = { fit: 'scroll' };

function noOverlap(items: readonly GridItem[]): boolean {
  for (let i = 0; i < items.length; i++) for (let j = i + 1; j < items.length; j++) if (collides(items[i]!, items[j]!)) return false;
  return true;
}

function inGrid(items: readonly GridItem[], rows = Infinity): boolean {
  return items.every((r) => [r.x, r.y, r.w, r.h].every(Number.isInteger) && r.x >= 0 && r.y >= 0 && r.w >= 1 && r.h >= 1 && r.x + r.w <= GRID_COLS && r.y + r.h <= rows);
}

test('24 columns, 12 rows on a fit page', () => {
  assert.equal(GRID_COLS, 24);
  assert.equal(FIT_ROWS, 12);
});

test('collides: sharing a cell collides, touching does not', () => {
  assert.ok(collides(it('a', 0, 0, 2, 2), it('b', 1, 1, 2, 2)));
  assert.ok(!collides(it('a', 0, 0, 2, 2), it('b', 2, 0, 2, 2)));
  assert.ok(!collides(it('a', 0, 0, 2, 2), it('b', 0, 2, 2, 2)));
  assert.ok(collides(it('a', 0, 0, 24, 1), it('b', 23, 0, 1, 1)));
});

test('clampToRange: whole numbers, the size range, inside the grid', () => {
  const ranges = { a: { min: [6, 4], max: [12, 8] } as const };
  assert.deepEqual(clampToRange(it('a', 30, -2, 2, 20), { ...FIT, ranges }), it('a', 18, 0, 6, 8));
  assert.deepEqual(clampToRange(it('b', 1.4, 2.6, 3.5, 2.2), FIT), it('b', 1, 3, 4, 2));
  assert.deepEqual(clampToRange(it('b', NaN, Infinity, NaN, -5), FIT), it('b', 0, 0, 1, 1));
  assert.deepEqual(clampToRange(it('b', 0, 50, 4, 4), FIT), it('b', 0, 8, 4, 4));
  assert.deepEqual(clampToRange(it('b', 0, 50, 4, 4), SCROLL), it('b', 0, 50, 4, 4));
  // A range wider than the grid is cut to it.
  assert.deepEqual(clampToRange(it('c', 0, 0, 40, 1), { ...FIT, ranges: { c: { min: [30, 1], max: [40, 2] } } }), it('c', 0, 0, 24, 1));
});

test('firstFree: top row first, then left; null when a fit page is full', () => {
  const items = [it('a', 0, 0, 10, 12), it('b', 10, 0, 7, 6)];
  assert.deepEqual(firstFree(items, 7, 6, FIT), { x: 17, y: 0 });
  assert.deepEqual(firstFree(items, 8, 6, FIT), { x: 10, y: 6 });
  assert.equal(firstFree([it('a', 0, 0, 24, 12)], 1, 1, FIT), null);
  assert.deepEqual(firstFree([it('a', 0, 0, 24, 12)], 1, 1, SCROLL), { x: 0, y: 12 });
  assert.equal(firstFree([], 25, 1, FIT), null);
  assert.equal(firstFree([], 1.5, 1, FIT), null);
});

test('move on a fit page: a drop that does not fit snaps back', () => {
  const items = [it('a', 0, 0, 10, 12), it('b', 10, 0, 7, 12), it('c', 17, 0, 7, 12)];
  const bad = move(items, 'c', 12, 0, FIT);
  assert.equal(bad.ok, false);
  assert.deepEqual(bad.items, items);
  const freed = [it('a', 0, 0, 10, 6), it('b', 10, 0, 7, 12)];
  const good = move(freed, 'a', -3, 6, FIT);
  assert.equal(good.ok, true);
  assert.deepEqual(good.items, [it('a', 0, 6, 10, 6), it('b', 10, 0, 7, 12)], 'x clamped into the grid');
  assert.equal(move(items, 'zz', 0, 0, FIT).ok, false);
});

test('move on a scroll page: the others are pushed down, nothing overlaps', () => {
  const items = [it('a', 0, 0, 12, 4), it('b', 12, 0, 12, 4), it('c', 0, 4, 24, 3)];
  const out = move(items, 'c', 6, 0, SCROLL);
  assert.equal(out.ok, true);
  assert.deepEqual(out.items, [it('a', 0, 3, 12, 4), it('b', 12, 3, 12, 4), it('c', 0, 0, 24, 3)]);
  assert.ok(noOverlap(out.items));
});

test('resize: kept in range; a fit page refuses a size that overlaps', () => {
  const ranges = { a: { min: [4, 2], max: [12, 6] } as const };
  const items = [it('a', 0, 0, 6, 4), it('b', 12, 0, 6, 4)];
  assert.deepEqual(resize(items, 'a', 20, 20, { ...FIT, ranges }).items[0], it('a', 0, 0, 12, 6));
  const over = resize([it('a', 0, 0, 6, 4), it('b', 6, 0, 6, 4)], 'a', 8, 4, FIT);
  assert.equal(over.ok, false);
  const pushed = resize([it('a', 0, 0, 6, 4), it('b', 0, 4, 6, 4)], 'a', 6, 6, SCROLL);
  assert.deepEqual(pushed.items, [it('a', 0, 0, 6, 6), it('b', 0, 6, 6, 4)]);
});

test('compact: scroll pushes down, fit moves to a free place or leaves out; duplicates keep the first', () => {
  const s = compact([it('a', 0, 0, 12, 4), it('b', 6, 2, 12, 4), it('a', 0, 0, 1, 1)], SCROLL);
  assert.deepEqual(s.items, [it('a', 0, 0, 12, 4), it('b', 6, 4, 12, 4)]);
  const f = compact([it('a', 0, 0, 24, 6), it('b', 0, 0, 12, 6), it('c', 0, 0, 24, 12)], FIT);
  assert.deepEqual(f.items, [it('a', 0, 0, 24, 6), it('b', 0, 6, 12, 6)]);
  assert.deepEqual(f.dropped, ['c']);
});

test('hostile: 10 000 panels are capped, not laid out one by one', () => {
  const many = Array.from({ length: 10_000 }, (_, i) => it(`p${i}`, 0, 0, 1, 1));
  const t = performance.now();
  const out = compact(many, FIT);
  assert.equal(out.items.length + out.dropped.length, 10_000);
  assert.ok(out.items.length <= GRID_MAX_ITEMS);
  assert.ok(noOverlap(out.items) && inGrid(out.items, FIT_ROWS));
  const r = reflow(many, SCROLL);
  assert.equal(r.items.length, GRID_MAX_ITEMS);
  assert.ok(performance.now() - t < 2000);
});

test('reflow: reading order, widths scaled and clamped, rows left to right; a fit page leaves out the rest', () => {
  const items = [it('c', 0, 6, 24, 6), it('b', 12, 0, 12, 6), it('a', 0, 0, 12, 6)];
  const wide = reflow(items, { fit: 'scroll', scale: 2 });
  assert.deepEqual(wide.items, [it('a', 0, 0, 24, 6), it('b', 0, 6, 24, 6), it('c', 0, 12, 24, 6)]);
  const narrow = reflow(items, { fit: 'scroll', scale: 0.5, ranges: { c: { min: [16, 2], max: [24, 12] } } });
  assert.deepEqual(narrow.items, [it('a', 0, 0, 6, 6), it('b', 6, 0, 6, 6), it('c', 0, 6, 16, 6)]);
  const fit = reflow(items, { fit: 'height', scale: 2 });
  assert.deepEqual(fit.items.map((i) => i.p), ['a', 'b']);
  assert.deepEqual(fit.dropped, ['c']);
});

test('inputs are never changed', () => {
  const items = [it('a', 0, 0, 12, 4), it('b', 6, 2, 12, 4)];
  const copy = structuredClone(items);
  compact(items, SCROLL);
  move(items, 'a', 3, 3, SCROLL);
  resize(items, 'b', 2, 2, FIT);
  reflow(items, { fit: 'scroll', scale: 3 });
  assert.deepEqual(items, copy);
});

// Review fixes: inherited members are not ranges; the cap keeps the pinned panel; a failed
// move changes nothing.
test('a panel id named like an Object member has no range (never throws)', () => {
  for (const p of ['constructor', '__proto__', 'toString', 'hasOwnProperty']) {
    const it = { p, x: 0, y: 0, w: 2, h: 2 };
    assert.deepEqual(clampToRange(it, { fit: 'height', ranges: {} }), it, p);
    assert.equal(compact([it], { fit: 'height', ranges: {} }).items.length, 1, p);
    assert.equal(move([it], p, 1, 1, { fit: 'scroll', ranges: {} }).ok, true, p);
    assert.equal(resize([it], p, 3, 3, { fit: 'height', ranges: {} }).ok, true, p);
    assert.equal(reflow([it], { fit: 'scroll', scale: 2, ranges: {} }).items.length, 1, p);
  }
  // A range of the wrong shape is no range either.
  const bad = { a: { min: 5, max: null } } as unknown as GridOpts['ranges'];
  assert.deepEqual(clampToRange({ p: 'a', x: 0, y: 0, w: 30, h: 2 }, { fit: 'height', ranges: bad }), { p: 'a', x: 0, y: 0, w: GRID_COLS, h: 2 });
});

test('over the cap on a scroll page: the moved panel is kept, a move that fails changes nothing', () => {
  const many: GridItem[] = Array.from({ length: GRID_MAX_ITEMS + 6 }, (_, i) => ({ p: `p${i}`, x: 0, y: i * 2, w: 4, h: 2 }));
  const last = many.at(-1)!.p;
  const c = compact(many, SCROLL, last);
  assert.ok(c.items.some((i) => i.p === last), 'the pinned one is inside the cap');
  assert.equal(c.items.length, GRID_MAX_ITEMS);
  for (const p of [last, 'p0']) {
    const r = move(many, p, 5, 0, SCROLL);
    assert.equal(r.ok, false);
    assert.deepEqual(r.items, many, 'the items as given');
    const z = resize(many, p, 6, 3, SCROLL);
    assert.equal(z.ok, false);
    assert.deepEqual(z.items, many);
  }
});
