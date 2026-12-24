// Screen shapes, arrangements and input kinds (lib/designer/shapes.ts;
// docs/plans/specs/v2-panel-designer.md 5.4 and 10).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FIT_ROWS, GRID_COLS, collides, type GridItem } from '../src/lib/cockpit/grid.ts';
import { SHAPES, TOUCH_MIN_PX, arrangementFor, inputKindOf, nearestShape, pressable, reflowScale, shapeOf, touchIssues, type Shape, type TouchPanel } from '../src/lib/designer/shapes.ts';

test('shapeOf: the screens of the spec', () => {
  const cases: [number, number, Shape][] = [
    [2560, 720, 'strip'],
    [1920, 540, 'strip'],
    [5120, 1440, 'strip'],
    [1920, 1080, 'wide'],
    [1920, 1200, 'wide'],
    [2560, 1080, 'wide'], // 21:9
    [800, 390, 'wide'], // phone lying down
    [1024, 768, 'desk'],
    [1500, 1000, 'desk'],
    [1000, 1000, 'desk'],
    [768, 1024, 'tall'], // tablet upright
    [1080, 1920, 'tall'], // monitor turned upright
    [390, 844, 'tall'], // phone upright
    [720, 2560, 'column'],
    [480, 1707, 'column'],
  ];
  for (const [w, h, s] of cases) assert.equal(shapeOf(w, h), s, `${w}x${h}`);
  assert.equal(shapeOf(0, 100), null);
  assert.equal(shapeOf(NaN, 100), null);
  assert.equal(shapeOf(100, -1), null);
});

test('nearestShape: itself when there, else the nearest; ties go to the wider; none gives null', () => {
  for (const s of SHAPES) assert.equal(nearestShape(SHAPES, s), s);
  assert.equal(nearestShape(['wide', 'column'], 'tall'), 'column');
  assert.equal(nearestShape(['wide', 'tall'], 'desk'), 'wide');
  assert.equal(nearestShape(['strip'], 'column'), 'strip');
  assert.equal(nearestShape([], 'wide'), null);
  // Every pair picks one of the shapes it has.
  for (const a of SHAPES) for (const b of SHAPES) assert.ok([a, b].includes(nearestShape([a, b], b)!));
});

const SIZES = { wide: [1920, 1080], strip: [2560, 720], desk: [1024, 768], tall: [1080, 1920], column: [720, 2560] } as const satisfies Record<Shape, readonly [number, number]>;
const base: GridItem[] = [
  { p: 'flight', x: 0, y: 0, w: 10, h: 12 },
  { p: 'tracker', x: 10, y: 0, w: 7, h: 6 },
  { p: 'controls', x: 10, y: 6, w: 7, h: 6 },
  { p: 'alerts', x: 17, y: 0, w: 7, h: 12 },
];
const ranges = { flight: { min: [6, 4], max: [24, 12] }, tracker: { min: [4, 3], max: [24, 12] }, controls: { min: [4, 3], max: [24, 12] }, alerts: { min: [4, 3], max: [24, 12] } } as const;

test('reflow for every pair of shapes: whole numbers, in the grid, no overlap, within each range', () => {
  for (const from of SHAPES) {
    for (const to of SHAPES) {
      const [w, h] = SIZES[to];
      for (const fit of ['height', 'scroll'] as const) {
        const a = arrangementFor({ [from]: base }, w, h, { fit, ranges });
        assert.ok(a, `${from}->${to}`);
        assert.equal(a.shape, to);
        assert.equal(a.automatic, from !== to);
        assert.equal(a.from, from);
        const rows = fit === 'height' ? FIT_ROWS : Infinity;
        for (const r of a.items) {
          assert.ok([r.x, r.y, r.w, r.h].every(Number.isInteger));
          assert.ok(r.x >= 0 && r.y >= 0 && r.x + r.w <= GRID_COLS && r.y + r.h <= rows, `${from}->${to} ${fit} ${JSON.stringify(r)}`);
          const rg = ranges[r.p as keyof typeof ranges];
          assert.ok(r.w >= rg.min[0] && r.w <= rg.max[0] && r.h >= rg.min[1] && r.h <= rg.max[1]);
        }
        for (let i = 0; i < a.items.length; i++) for (let j = i + 1; j < a.items.length; j++) assert.ok(!collides(a.items[i]!, a.items[j]!));
        assert.equal(a.items.length + a.dropped.length, base.length);
        if (fit === 'scroll') assert.deepEqual(a.dropped, [], 'a scroll page drops nothing');
      }
    }
  }
  assert.ok(reflowScale('wide', 'tall') > 1 && reflowScale('tall', 'wide') < 1);
});

test('a turned device swaps arrangement and saves nothing; a panel left out of a shape stays out', () => {
  const tallOwn: GridItem[] = [{ p: 'flight', x: 0, y: 0, w: 24, h: 6 }];
  const doc = { wide: base, tall: tallOwn };
  const before = structuredClone(doc);
  const upright = arrangementFor(doc, 1080, 1920, { fit: 'scroll', ranges });
  assert.equal(upright?.shape, 'tall');
  assert.equal(upright?.automatic, false);
  assert.deepEqual(upright?.items.map((i) => i.p), ['flight'], 'tracker, controls and alerts stay out of tall');
  const flat = arrangementFor(doc, 1920, 1080, { fit: 'scroll', ranges });
  assert.deepEqual(flat?.items, base);
  const back = arrangementFor(doc, 1080, 1920, { fit: 'scroll', ranges });
  assert.deepEqual(back, upright);
  assert.deepEqual(doc, before, 'nothing saved by turning');
  // Round trip through JSON (export and import) keeps the omission.
  const again = arrangementFor(JSON.parse(JSON.stringify(doc)), 1080, 1920, { fit: 'scroll', ranges });
  assert.deepEqual(again?.items.map((i) => i.p), ['flight']);
  assert.equal(arrangementFor({}, 100, 100, { fit: 'scroll' })?.items.length, 0);
});

test('input kinds: an overlay is always view; a hand-set kind wins; a coarse pointer means touch', () => {
  assert.equal(inputKindOf({ coarsePointer: true, overlay: true, chosen: 'touch' }), 'view');
  assert.equal(inputKindOf({ coarsePointer: true, overlay: false }), 'touch');
  assert.equal(inputKindOf({ coarsePointer: false, overlay: false }), 'pointer');
  assert.equal(inputKindOf({ coarsePointer: false, overlay: false, chosen: 'touch' }), 'touch');
  assert.equal(inputKindOf({ coarsePointer: true, overlay: false, chosen: 'view' }), 'view');
  assert.equal(inputKindOf({ coarsePointer: true, overlay: false, chosen: 'mouse' }), 'touch');
  assert.equal(pressable('view'), false);
  assert.equal(pressable('touch'), true);
  assert.equal(pressable('pointer'), true);
});

test('touchIssues: a 43 px button is flagged, a 44 px one passes, nested ones too', () => {
  assert.equal(TOUCH_MIN_PX, 44);
  const panel = (w: number): TouchPanel => ({
    elements: [
      { kind: 'button', at: [0, 0, w, w] },
      { kind: 'readout', at: [12, 0, 1, 1] },
      { kind: 'stack', at: [0, 12, 24, 12], cases: [{ elements: [{ kind: 'button', at: [0, 12, w, w] }] }], else: [{ kind: 'button', at: [0, 12, 1, 1] }] },
    ],
  });
  // 4 cells of a 264 px tile = 44 px; of a 258 px tile = 43 px.
  assert.deepEqual(touchIssues(panel(4), 264).map((i) => i.path), ['elements.2.else.0']);
  const small = touchIssues(panel(4), 258);
  assert.deepEqual(small.map((i) => i.path), ['elements.0', 'elements.2.cases.0.elements.0', 'elements.2.else.0']);
  assert.deepEqual([small[0]!.w, small[0]!.h], [43, 43]);
  // A wide tile with a tall-only inner arrangement uses the default elements; a tall tile uses its own.
  const shaped: TouchPanel = { elements: [{ kind: 'button', at: [0, 0, 24, 24] }], shapes: { tall: { elements: [{ kind: 'button', at: [0, 0, 1, 1] }] } } };
  assert.deepEqual(touchIssues(shaped, { w: 960, h: 540 }), []);
  assert.deepEqual(touchIssues(shaped, { w: 540, h: 960 }).map((i) => i.path), ['shapes.tall.elements.0']);
  assert.deepEqual(touchIssues(shaped, 0), []);
});
