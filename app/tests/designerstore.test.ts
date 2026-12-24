// The layouts document on the TypeScript side (lib/designer/layouts.ts): rebuilt by allowlist on
// every load, the save document built from parsed items only, through the browser mock's rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { docForSave, emptyLayouts, loadLayouts, userPanelCount } from '../src/lib/designer/layouts.ts';
import { createCockpitMock } from '../src/lib/contract/mock-cockpit.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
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

test('the Live screen preview card shows with a user panel or the developer flag', async () => {
  const { previewShown, DESIGNER_PREVIEW_KEY } = await import('../src/lib/designer/preview.ts');
  assert.equal(previewShown(0, null), false);
  assert.equal(previewShown(0, '0'), false);
  assert.equal(previewShown(0, '1'), true);
  assert.equal(previewShown(2, null), true);
  assert.equal(DESIGNER_PREVIEW_KEY, 'starorg.designer.preview');
});
