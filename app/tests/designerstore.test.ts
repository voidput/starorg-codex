// The layouts document on the TypeScript side (lib/designer/layouts.ts): rebuilt by allowlist on
// every load, the save document built from what was changed and the rest as it came, through the
// browser mock's rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { designsOf, docForSave, dropDesign, dropPanel, emptyLayouts, loadLayouts, putDesign, putLook, putPanel, userPanelCount } from '../src/lib/designer/layouts.ts';
import { createCockpitMock } from '../src/lib/contract/mock-cockpit.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_LOOKS } from '../src/lib/designer/look.ts';
import type { CockpitLayoutsView } from '../src/lib/contract/cockpit.ts';

const fail = (code: string, m: string): never => {
  throw Object.assign(new Error(m), { code });
};

test('load rebuilds panels and looks; unreadable ones are listed, hostile fields dropped', () => {
  const view = {
    state: 'ok',
    doc: {
      v: 1,
      rev: 4,
      panels: {
        good: { ...BUILTIN_PANELS['builtin-gear-lights'], evil: '<script>', name: 'Mine' },
        danger: { format: 'starorg-codex-panel', version: 1, name: 'D', size: { default: [4, 4] }, elements: [{ kind: 'button', at: [0, 0, 24, 24], action: 'v_self_destruct' }] },
        notpanel: { hello: 1 },
        'bad id': { format: 'starorg-codex-panel', version: 1 },
      },
      looks: { mine: { ...BUILTIN_LOOKS.dark, name: 'Night' }, broken: { format: 'x' } },
      layouts: [{ name: 'Flight deck' }, 7],
    },
  } as unknown as CockpitLayoutsView;
  const l = loadLayouts(view);
  assert.equal(l.rev, 4);
  assert.deepEqual(Object.keys(l.panels).sort(), ['danger', 'good']);
  assert.ok(!('evil' in l.panels.good!.panel));
  assert.equal(l.panels.good!.panel.name, 'Mine');
  assert.equal(l.panels.danger!.panel.elements.length, 1, 'a stored dangerous button stays (the user kept it)');
  assert.equal(l.looks.mine!.name, 'Night');
  assert.deepEqual(l.dropped.map((d) => `${d.kind}:${d.id}`).sort(), ['look:broken', 'panel:notpanel']);
  assert.equal(l.layouts.length, 1);
  assert.equal(userPanelCount(l), 2);
  assert.equal(userPanelCount(loadLayouts(null)), 0);
});

test('save then load round-trips through the mock, with base_rev', () => {
  const m = createCockpitMock(fail);
  let l = loadLayouts(m.handlers.cockpit_layouts_get());
  assert.equal(l.state, 'none');
  const next = { ...emptyLayouts(), rev: l.rev, panels: { p1: { panel: BUILTIN_PANELS['builtin-speed']!, issues: [], newer: [] } }, looks: { l1: BUILTIN_LOOKS.hud } };
  l = loadLayouts(m.handlers.cockpit_layouts_save({ req: { doc: docForSave(next), base_rev: 0 } }));
  assert.equal(l.rev, 1);
  assert.deepEqual(l.panels.p1!.panel, JSON.parse(JSON.stringify(BUILTIN_PANELS['builtin-speed'])));
  assert.deepEqual(l.panels.p1!.issues, []);
  assert.deepEqual(l.looks.l1, BUILTIN_LOOKS.hud);
  assert.throws(() => m.handlers.cockpit_layouts_save({ req: { doc: docForSave(next), base_rev: 0 } }), { code: 'stale' });
});

test('what a later version wrote stays in every item that is not changed here', () => {
  const panel = { ...BUILTIN_PANELS['builtin-gear-lights'], name: 'Mine', later: { a: 1 } };
  const design = (id: string) => ({ kind: 'design', id, name: id, hints: { shape: 'wide', look: 'hud', later: 1 }, later: [1], pages: [{ id: 'p', name: 'P', panels: [{ id: 'x', panel: 'mine', later: true }], forms: {}, later: 'x' }] });
  const doc = {
    v: 1, rev: 2, panels: { mine: panel, other: panel }, looks: { night: { ...BUILTIN_LOOKS.dark, name: 'Night', later: 2 } },
    layouts: [design('one'), design('two'), design('two'), { kind: 'later-kind' }],
    overlays: { 'panel-1': { name: 'O', panel: 'mine', look: 'hud', w: 480, h: 360, crime_stat: false, later: 3 } },
    overlay_designs: { 'overlay-2': { ...JSON.parse(JSON.stringify(BUILTIN_OVERLAYS[0]!.design)), id: 'overlay-2', later: 4 } },
  };
  const l = loadLayouts({ state: 'ok', doc: structuredClone(doc) } as unknown as CockpitLayoutsView);
  const saved = (p: object) => JSON.parse(JSON.stringify(docForSave({ ...l, ...p })));
  assert.ok(Object.keys(l.overlays).length && Object.keys(l.overlayDesigns).length);
  const same = saved({});
  for (const k of ['panels', 'looks', 'layouts', 'overlays', 'overlay_designs'] as const) assert.deepEqual(same[k], doc[k], k);
  // One design, one panel and one look changed: only those lose it.
  const { designs } = designsOf(l);
  const third = designs[2]!.id;
  let next = putDesign(l, { ...designs[0]!, name: 'Changed' });
  next = putPanel(next, 'mine', { ...l.panels.mine!.panel, name: 'Changed' });
  next = putLook(next, 'night', { ...l.looks.night!, name: 'Changed' });
  const out = saved(next);
  assert.deepEqual([out.layouts[0].name, out.layouts[0].later], ['Changed', undefined]);
  assert.deepEqual(out.layouts.slice(1), [doc.layouts[1], { ...doc.layouts[2], id: third }, doc.layouts[3]]);
  assert.deepEqual([out.panels.mine.name, out.panels.mine.later, out.panels.other], ['Changed', undefined, panel]);
  assert.deepEqual([out.looks.night.name, out.looks.night.later], ['Changed', undefined]);
  // Deleted: that one goes, the others as they were.
  assert.deepEqual(saved(dropDesign(l, 'one')).layouts.slice(0, 1), [doc.layouts[1]]);
  assert.deepEqual(saved(dropPanel(l, 'mine')).panels, { other: panel });
  // Changed in place, which nothing should do: the change is saved all the same.
  l.panels.other!.panel.name = 'In place';
  assert.equal(saved({}).panels.other.name, 'In place');
});
