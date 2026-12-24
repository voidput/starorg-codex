// The two dashboards (lib/designer/builtins/_dashboard.ts): which page shows for what the player does,
// over the synthetic signals, and that both hold the same pages under the same rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_DESIGNS, builtinDesignOf } from '../src/lib/designer/builtins/designs.ts';
import { wantedPage } from '../src/lib/designer/pageLogic.ts';
import { toRuleValues } from '../src/lib/designer/values.ts';
import { PREVIEW_T, sampleValues } from '../src/lib/designer/viewer.ts';

const both = ['builtin-design-dashboard', 'builtin-design-dashboard-phone'].map((id) => builtinDesignOf(id)!);
const values = (step: Parameters<typeof sampleValues>[0], more: Record<string, string | number | boolean> = {}) => ({ ...toRuleValues(sampleValues(step, PREVIEW_T)), ...more });
const show = (v: Record<string, string | number | boolean>) => {
  const got = both.map((d) => wantedPage(d.logic!, v, d.pages.map((p) => p.id)));
  assert.equal(got[0], got[1], 'the two dashboards agree');
  return got[0];
};

test('they lead the ready-made list and hold the same pages in the same order', () => {
  assert.deepEqual(BUILTIN_DESIGNS.slice(0, 2).map((b) => b.design.id), both.map((d) => d.id));
  assert.deepEqual(both[0]!.pages.map((p) => [p.id, p.name]), both[1]!.pages.map((p) => [p.id, p.name]));
  assert.deepEqual(both[0]!.logic, both[1]!.logic);
});

test('each activity shows its page; nothing known shows the first', () => {
  for (const s of ['ship', 'quantum', 'mining', 'salvage', 'ground', 'foot'] as const) assert.equal(show(values(s)), s);
  assert.equal(show({}), 'ship');
});

test('combat: guns mode outside NAV, or an attack whatever the mode; never in a ground vehicle', () => {
  assert.equal(show(values('ship', { 'control.operator_mode': 'GUNS' })), 'combat');
  assert.equal(show(values('ship', { 'control.operator_mode': 'GUNS', 'control.master_mode': 'NAV' })), 'ship');
  assert.equal(show(values('mining', { 'alert.missile_incoming': true })), 'combat');
  assert.equal(show(values('ground', { 'control.operator_mode': 'GUNS', 'alert.hit_warning': true })), 'ground');
});

test('gear down keeps the Ship page for the landing, but not through an attack', () => {
  assert.equal(show(values('ship', { 'control.operator_mode': 'GUNS', 'control.gear': 'DOWN' })), 'ship');
  assert.equal(show(values('ship', { 'control.gear': 'DOWN', 'alert.missile_locked': true })), 'combat');
});
