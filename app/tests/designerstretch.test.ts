/** Sizing a panel by its sides: its neighbours make room (lib/cockpit/grid.ts `stretch`). */
import assert from 'node:assert/strict';
import test from 'node:test';
import { collides, stretch, type GridItem, type GridOpts, type Sides } from '../src/lib/cockpit/grid.ts';

const opts: GridOpts = { fit: 'height', ranges: { a: { min: [2, 2], max: [16, 12] }, b: { min: [4, 2], max: [24, 12] }, c: { min: [4, 2], max: [24, 12] } } };
const it = (p: string, x: number, y: number, w: number, h: number): GridItem => ({ p, x, y, w, h });
const E: Sides = { x: 1, y: 0 };
const row = [it('a', 0, 0, 8, 12), it('b', 8, 0, 8, 12), it('c', 16, 0, 8, 12)];

test('on a full page a neighbour gives up size, then moves on and squeezes the next', () => {
  assert.deepEqual(stretch(row, 'a', E, 3, 0, opts), { items: [it('a', 0, 0, 11, 12), it('b', 11, 0, 5, 12), it('c', 16, 0, 8, 12)], limited: false });
  assert.deepEqual(stretch(row, 'a', E, 6, 0, opts).items, [it('a', 0, 0, 14, 12), it('b', 14, 0, 4, 12), it('c', 18, 0, 6, 12)]);
});

test('it stops at its own largest and least size, and where the neighbours have no more to give', () => {
  const most = stretch(row, 'a', E, 20, 0, opts);
  assert.deepEqual([most.items[0]!.w, most.limited], [16, true]);
  assert.deepEqual(stretch(row, 'a', E, -20, 0, opts).items[0], it('a', 0, 0, 2, 12));
  const c = stretch(row, 'c', { x: -1, y: 0 }, -20, 0, opts);
  assert.deepEqual(c.items, [it('a', 0, 0, 2, 12), it('b', 2, 0, 4, 12), it('c', 6, 0, 18, 12)]);
});

test('from any side or corner nothing overlaps, leaves the page or goes under its least size', () => {
  const page = [it('a', 0, 0, 8, 6), it('b', 8, 0, 8, 6), it('c', 16, 0, 8, 6), it('d', 0, 6, 12, 6), it('e', 12, 6, 12, 6)];
  for (const p of page) for (const x of [-1, 0, 1] as const) for (const y of [-1, 0, 1] as const) for (const dx of [-9, -2, 3, 11]) for (const dy of [-7, 2, 5]) {
    const { items } = stretch(page, p.p, { x, y }, dx, dy, opts);
    assert.equal(items.length, page.length);
    items.forEach((a, i) => {
      assert.ok(a.x >= 0 && a.y >= 0 && a.x + a.w <= 24 && a.y + a.h <= 12 && a.w >= 1 && a.h >= 1);
      const least = opts.ranges![a.p]?.min ?? [1, 1];
      assert.ok(a.w >= least[0] && a.h >= least[1]);
      items.slice(i + 1).forEach((b) => assert.ok(!collides(a, b), `${p.p} ${x},${y} ${dx},${dy}: ${a.p} on ${b.p}`));
    });
  }
});

test('an unknown panel changes nothing', () => assert.deepEqual(stretch(row, 'x', E, 2, 0, opts), { items: row, limited: true }));
