// Screen designs (lib/designer/designs.ts): rebuilt by allowlist with caps, an arrangement per
// shape (automatic until customised), the page editor's moves, and the layouts document.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_PAGES, MAX_PAGE_PANELS, PAGE_GRID, SHAPE_SIZE, addPage, addPanel, customiseShape, designLookRefs, designPanelRefs, duplicateDesign, layoutsFor, leaveOut, movePanel, newDesign, nextPanelId, pageArrangement, parseDesign, parseDesigns, putBack, removePage, removePanel, resetShape, resizePanel, shapeArrangement } from '../src/lib/designer/designs.ts';
import { designsOf, dropDesign, emptyLayouts, putDesign } from '../src/lib/designer/layouts.ts';
import { collides } from '../src/lib/cockpit/grid.ts';

const make = () => {
  let d = newDesign('d1', 'Flight deck', 'wide', 'hud', 'touch');
  d = addPanel(d, 0, 'wide', 'builtin-speed', [8, 6], {}, 'p1')!;
  d = addPanel(d, 0, 'wide', 'builtin-fuel', [8, 6], {}, 'p2')!;
  return d;
};

test('a new design has one page and the shape it was made for; panels go to the first free place', () => {
  const d = make();
  assert.equal(d.pages.length, 1);
  assert.deepEqual(d.pages[0]!.forms.wide, [{ p: 'p1', x: 0, y: 0, w: 8, h: 6 }, { p: 'p2', x: 8, y: 0, w: 8, h: 6 }]);
  assert.equal(nextPanelId(d.pages[0]!), 'p3');
  assert.deepEqual(designPanelRefs(d), ['builtin-speed', 'builtin-fuel']);
  assert.deepEqual(designLookRefs(d), ['hud']);
});

test('other shapes are automatic (reflowed) until customised; reset makes them automatic again', () => {
  let d = make();
  const tall = shapeArrangement(d.pages[0]!, 'tall');
  assert.equal(tall.automatic, true);
  assert.equal(tall.from, 'wide');
  d = customiseShape(d, 0, 'tall');
  assert.equal(shapeArrangement(d.pages[0]!, 'tall').automatic, false);
  d = movePanel(d, 0, 'tall', 'p2', 0, 6)!;
  assert.ok(d, 'moved in its own arrangement');
  assert.deepEqual(d.pages[0]!.forms.wide![1], { p: 'p2', x: 8, y: 0, w: 8, h: 6 }, 'the wide one is untouched');
  d = resetShape(d, 0, 'tall');
  assert.equal(shapeArrangement(d.pages[0]!, 'tall').automatic, true);
  // A screen size picks its shape: 2560x720 is a strip, reflowed from wide.
  const a = pageArrangement(d.pages[0]!, 2560, 720)!;
  assert.equal(a.shape, 'strip');
  assert.equal(a.automatic, true);
});

test('moves and resizes snap back on another panel; ranges hold', () => {
  const d = make();
  assert.equal(movePanel(d, 0, 'wide', 'p2', 4, 0), null);
  const ranges = { p1: { min: [6, 4] as const, max: [12, 8] as const } };
  const r = resizePanel(d, 0, 'wide', 'p1', 30, 30, ranges);
  assert.equal(r, null, 'would grow onto p2');
  const r2 = resizePanel(d, 0, 'wide', 'p1', 2, 2, ranges)!;
  assert.deepEqual(r2.pages[0]!.forms.wide![0], { p: 'p1', x: 0, y: 0, w: 6, h: 4 });
});

test('a panel left out of one shape stays out after a round trip; put back returns it', () => {
  let d = make();
  d = leaveOut(d, 0, 'tall', 'p2');
  const again = parseDesign(JSON.parse(JSON.stringify(d)))!.design;
  assert.deepEqual(again, d);
  assert.ok(!again.pages[0]!.forms.tall!.some((it) => it.p === 'p2'));
  assert.ok(again.pages[0]!.forms.wide!.some((it) => it.p === 'p2'));
  d = putBack(d, 0, 'tall', 'p2', [8, 6])!;
  assert.ok(d.pages[0]!.forms.tall!.some((it) => it.p === 'p2'));
  d = removePanel(d, 0, 'p2');
  assert.equal(d.pages[0]!.panels.length, 1);
  assert.ok(!Object.values(d.pages[0]!.forms).some((f) => f!.some((it) => it.p === 'p2')));
});

test('pages: add up to the limit, remove keeps one; duplicate makes a variant', () => {
  let d = make();
  for (let i = 0; i < MAX_PAGES + 2; i++) d = addPage(d, `P${i}`) ?? d;
  assert.equal(d.pages.length, MAX_PAGES);
  for (let i = 0; i < MAX_PAGES + 2; i++) d = removePage(d, 0);
  assert.equal(d.pages.length, 1);
  const v = duplicateDesign(make(), 'd2', 'Flight deck, phone', 'tall');
  assert.equal(v.hints.shape, 'tall');
  assert.equal(v.id, 'd2');
});

test('parse: allowlist, caps, overlaps packed, unknown fields and bad refs dropped', () => {
  const raw = {
    kind: 'design',
    id: 'x',
    name: 'Mine‮',
    evil: '<script>',
    made_for: 'telepathy',
    hints: { shape: 'wide', look: 'phosphor', geometry: [1, 2] },
    pages: [
      {
        id: 'a',
        name: 'One',
        panels: [{ id: 'p1', panel: 'builtin-speed' }, { id: 'p1', panel: 'dupe' }, { id: 'p2', panel: '../etc' }, { id: 'p3', panel: 'builtin-fuel' }],
        forms: { wide: [{ p: 'p1', x: 0, y: 0, w: 8, h: 6 }, { p: 'p3', x: 4, y: 0, w: 8, h: 6 }, { p: 'gone', x: 0, y: 0, w: 1, h: 1 }, { p: 'p1', x: 1.5, y: 0, w: 1, h: 1 }], huge: [] },
      },
      ...Array.from({ length: MAX_PAGES + 2 }, (_, i) => ({ id: `q${i}`, name: `Q${i}`, panels: Array.from({ length: 30 }, (_, k) => ({ id: `k${k}`, panel: 'builtin-g' })) })),
    ],
  };
  const r = parseDesign(raw)!;
  const d = r.design;
  assert.ok(!('evil' in d));
  assert.equal(d.made_for, undefined);
  assert.deepEqual(d.hints, { shape: 'wide', look: 'phosphor' });
  assert.equal(d.name, 'Mine');
  assert.equal(d.pages.length, MAX_PAGES);
  assert.deepEqual(d.pages[0]!.panels.map((p) => p.id), ['p1', 'p3']);
  const wide = d.pages[0]!.forms.wide!;
  assert.equal(wide.length, 2);
  assert.ok(!collides(wide[0]!, wide[1]!), 'overlap packed');
  assert.ok(!('huge' in d.pages[0]!.forms));
  assert.equal(d.pages[1]!.panels.length, MAX_PAGE_PANELS);
  assert.ok(r.issues.length > 0);
  assert.equal(parseDesign({ kind: 'layout' }), null);
});

test('the layouts array keeps other objects; designs are put and dropped by id', () => {
  const other = { name: 'Classic', surface: 'display' };
  const parsed = parseDesigns([other, make(), 7, { ...make(), id: 'd1' }]);
  assert.equal(parsed.designs.length, 2);
  assert.notEqual(parsed.designs[0]!.id, parsed.designs[1]!.id, 'a duplicate id is renamed');
  assert.deepEqual(parsed.others, [other]);
  let l = { ...emptyLayouts(), layouts: layoutsFor([], [other]) as never[] };
  l = { ...l, ...putDesign(l, make()) };
  assert.equal(designsOf(l).designs.length, 1);
  const renamed = { ...make(), name: 'Renamed' };
  l = { ...l, ...putDesign(l, renamed) };
  assert.equal(designsOf(l).designs[0]!.name, 'Renamed');
  assert.deepEqual(designsOf(l).others, [other]);
  l = { ...l, ...dropDesign(l, 'd1') };
  assert.equal(designsOf(l).designs.length, 0);
  assert.equal(l.layouts.length, 1);
});

test('every shape has a representative size of its own shape', async () => {
  const { shapeOf } = await import('../src/lib/designer/shapes.ts');
  for (const [s, [w, h]] of Object.entries(SHAPE_SIZE)) assert.equal(shapeOf(w, h), s);
  assert.equal(PAGE_GRID.rows, 12);
});

test('the mock demo document reads with no issue (renders use it)', async () => {
  const { demoCockpitDoc } = await import('../src/lib/contract/mock-cockpit.ts');
  const { loadLayouts } = await import('../src/lib/designer/layouts.ts');
  const l = loadLayouts({ doc: demoCockpitDoc(), state: 'ok' });
  assert.equal(l.dropped.length, 0);
  assert.deepEqual(l.panels['panel-demo0001']!.issues, []);
  const d = designsOf(l).designs[0]!;
  assert.equal(d.pages.length, 2);
  assert.equal(d.pages[0]!.panels.length, 7);
  assert.equal(d.pages[1]!.panels.length, 5);
});
