// The contact sheets' plan (scripts/render/plan.ts): a panel alone is drawn at sizes a page's grid
// gives it, at its usual and its smallest size on every screen, and a tile is the cell the page draws.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { clampToRange } from '../src/lib/cockpit/grid.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { PAGE_GRID } from '../src/lib/designer/designs.ts';
import { FRAMES, panelCells, plan, tilePx } from '../scripts/render/plan.ts';

test('every size of a panel alone is one the page grid gives it', () => {
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    for (const set of ['full', 'every', 'lean', 'default'] as const) {
      for (const [f, word, [w, h]] of panelCells(p.size, set)) {
        const it = clampToRange({ p: id, x: 0, y: 0, w, h }, { ...PAGE_GRID, ranges: { [id]: p.size } });
        assert.deepEqual([it.w, it.h], [w, h], `${id} ${set} ${f} ${word}`);
      }
    }
  }
});

test('full: the usual and the smallest size on every screen but an upright phone; every: there too', () => {
  for (const [id, p] of Object.entries(BUILTIN_PANELS)) {
    const cells = panelCells(p.size, 'every');
    assert.deepEqual(panelCells(p.size, 'full'), cells.filter((c) => c[0] !== 'phone-up' || c[1] === 'full width'));
    for (const f of Object.keys(FRAMES)) {
      const at = (word: string) => cells.find((c) => c[0] === f && c[1] === word)?.[2];
      assert.deepEqual(at('default'), p.size.default, `${id} ${f}`);
      assert.deepEqual(at('smallest') ?? at('default'), p.size.min, `${id} ${f}`);
    }
    assert.ok(panelCells(p.size, 'default').every((c) => c[1] === 'default'));
  }
});

test('a tile is the cell the page draws: 6 px around, 8 px between cells on touch, a lying phone scrolls', () => {
  // Desk 1024x768, touch: (1012 - 23 * 8) / 24 = 34.5 a column, (756 - 11 * 8) / 12 = 55.67 a row.
  assert.deepEqual(tilePx(FRAMES.desk!, 8, 4, 'touch'), { w: 332, h: 247, scale: 1 });
  assert.deepEqual(tilePx(FRAMES.desk!, 24, 12, 'touch'), { w: 1012, h: 756, scale: 1 });
  // A phone lying down keeps 640 px of page (fit.ts pageHeight).
  assert.equal(tilePx(FRAMES.phone!, 24, 12, 'touch').h, 628);
  assert.equal(tilePx(FRAMES.wide!, 24, 12, 'pointer').w, 1908);
});

test('a desk sheet has the panel at its usual and at its smallest size', () => {
  const [s] = plan({ panels: ['builtin-assists'], designs: [], looks: [], frames: ['desk'], samples: ['auto'], input: null });
  assert.deepEqual(s!.tiles.map((t) => t.title.split(', ').slice(0, 2).join(', ')), ['desk, default 8x4', 'desk, smallest 7x3']);
});

test('--at: the panels named, at the sizes given, on the screens chosen, and no other', () => {
  const sheets = plan({ panels: ['all'], designs: [], looks: [], frames: ['phone-up'], samples: ['auto'], input: null, at: { 'builtin-assists': [[18, 3], [24, 4]], 'builtin-speed': [] } });
  assert.deepEqual(sheets.map((s) => s.name), ['panel-assists-auto']);
  assert.deepEqual(sheets[0]!.tiles.map((t) => [t.title.split(', ').slice(0, 2).join(', '), t.w, t.h]), [['phone-up, asked 18x3', 282, 202], ['phone-up, asked 24x4', 378, 272]]);
});

test('--at: a screen of its own, a page with a message line drawn as DesignPage does', () => {
  const [s] = plan({ panels: ['all'], designs: [], looks: [], frames: ['phone-up-784-line'], samples: ['auto'], input: null, at: { 'builtin-speed': [[24, 3]] }, screens: { 'phone-up-784-line': { w: 390, h: 784, input: 'touch', line: true } } });
  // (772 - 11 * 8) / 11.62 = 58.9 a row: three of them and two gaps.
  assert.deepEqual(s!.tiles.map((t) => [t.title.split(', ').slice(0, 2).join(', '), t.w, t.h]), [['phone-up-784-line, asked 24x3', 378, 193]]);
  // Without `at` the screen is not one of the plan's.
  assert.throws(() => plan({ panels: ['builtin-speed'], designs: [], looks: [], frames: ['phone-up-784-line'], samples: ['auto'], input: null, screens: { 'phone-up-784-line': { w: 390, h: 784, input: 'touch' } } }));
});
