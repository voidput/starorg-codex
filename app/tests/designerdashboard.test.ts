// The two dashboards (lib/designer/builtins/_dashboard.ts): which page shows for what the player does,
// over the synthetic signals, and that both hold the same pages under the same rules.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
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

test('best first in the ready-made list; the two dashboards hold the same pages in the same order', () => {
  assert.deepEqual(BUILTIN_DESIGNS.slice(0, 5).map((b) => b.design.name), ['Full dashboard', 'Flight', 'Combat', 'Controls pad', 'Pocket']);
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
  // A lock is the missile lamp: it holds after an evaded missile, when the lock alert no longer does.
  assert.equal(show(values('ship', { 'control.gear': 'DOWN', 'ship.lamp.misl': 'major', 'alert.missile_locked': false })), 'combat');
});

test('a gunner has a page of his own; quantum mode shows the jump before it starts', () => {
  assert.equal(show(values('ship', { 'game.mode': 'gunner', 'alert.missile_incoming': true })), 'gunner');
  assert.equal(show(values('ship', { 'control.operator_mode': 'QUANTUM' })), 'quantum');
});

test('a smaller screen drops from the end of a page, never from its front', () => {
  for (const b of BUILTIN_DESIGNS) for (const p of b.design.pages) for (const [shape, items] of Object.entries(p.forms)) {
    const order = p.panels.map((x) => x.id).filter((id) => id !== 'pages');
    const shown = new Set(items!.map((i) => i.p));
    const gap = order.findIndex((id) => !shown.has(id));
    if (gap >= 0) assert.deepEqual(order.slice(gap).filter((id) => shown.has(id)), [], `${b.design.id} ${p.id} ${shape}`);
  }
});

test('the ship page shows peak G and the coupled, G-safe and ESP state in every shape but the narrow column', () => {
  const ids = both.map((d) => /builtin-flight-(live|large)/.exec(JSON.stringify(d.pages.find((p) => p.id === 'ship')))![0]);
  for (const id of ids) {
    const p = BUILTIN_PANELS[id]!;
    for (const [shape, elements] of [['main', p.elements] as const, ...Object.entries(p.shapes ?? {}).map(([k, v]) => [k, v!.elements] as const)]) {
      const text = JSON.stringify(elements);
      const want = ['ship.g', 'ship.g_peak', ...(shape === 'column' ? [] : ['control.ifcs.decoupled', 'control.ifcs.g_safe', 'control.ifcs.esp'])];
      for (const signal of want) assert.ok(text.includes(`"signal":"${signal}"`), `${id}, ${shape}: ${signal}`);
    }
  }
});
