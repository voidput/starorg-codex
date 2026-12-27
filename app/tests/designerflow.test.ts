// Designer steps and tabs (lib/designer/flow.ts): the steps strip is the first level, the tab row
// shows only the tabs of the open step; a step opens its last tab; deep links pick the start tab.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FIRST_TABS, STEP_TABS, parseTab, startTab, stepOfTab, tabForStep, tabsOfStep, type DesignerTab } from '../src/lib/designer/flow.ts';

const ALL: DesignerTab[] = ['panels', 'looks', 'screens', 'overlays', 'notifications'];

test('every tab is in exactly one step, and its step shows it', () => {
  for (const t of ALL) {
    const s = stepOfTab(t);
    assert.ok(tabsOfStep(s).includes(t), `${t} shown under ${s}`);
    assert.equal(Object.values(STEP_TABS).filter((l) => l.includes(t)).length, 1, t);
  }
  assert.deepEqual([...tabsOfStep('make')], ['panels', 'looks', 'notifications']);
  assert.deepEqual([...tabsOfStep('arrange')], ['screens', 'overlays']);
  assert.equal(stepOfTab('notifications'), 'make');
  assert.equal(stepOfTab('overlays'), 'arrange');
});

test('a step opens its last tab, else its first; a tab of another step is ignored', () => {
  assert.equal(tabForStep('make'), 'panels');
  assert.equal(tabForStep('arrange'), 'screens');
  assert.equal(tabForStep('make', { make: 'notifications' }), 'notifications');
  assert.equal(tabForStep('arrange', { ...FIRST_TABS, arrange: 'overlays' }), 'overlays');
  assert.equal(tabForStep('arrange', { arrange: 'looks' }), 'screens');
  for (const s of ['make', 'arrange'] as const) assert.equal(stepOfTab(FIRST_TABS[s]), s);
});

test('?dtab= values: known tabs only', () => {
  for (const t of ALL) assert.equal(parseTab(t), t);
  assert.equal(parseTab('alerts'), null);
  assert.equal(parseTab(''), null);
  assert.equal(parseTab(null), null);
  assert.equal(parseTab(undefined), null);
});

test('start tab: strip ask, then editNext, then ?dtab=, then Panels', () => {
  assert.equal(startTab({}), 'panels');
  assert.equal(startTab({ dtab: 'notifications' }), 'notifications');
  assert.equal(startTab({ dtab: 'overlays' }), 'overlays');
  assert.equal(startTab({ dtab: 'nope' }), 'panels');
  assert.equal(startTab({ editNext: 'd1', dtab: 'looks' }), 'screens', 'Screens > Edit opens Screens');
  assert.equal(startTab({ editNext: 'ov-slot', newOverlay: true }), 'overlays', 'a new overlay slot opens Overlays');
  assert.equal(startTab({ ask: 'looks', editNext: 'd1', dtab: 'screens' }), 'looks', 'the strip asked first');
  assert.equal(startTab({ ask: null, editNext: null, dtab: null }), 'panels');
});
