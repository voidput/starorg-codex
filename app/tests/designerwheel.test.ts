// The radial wheel element: layout, hit test, arrow keys (src/lib/designer/wheel.ts), its schema,
// touch check and the built-in wheel panels (docs/plans/specs/radial-wheel.md). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_SLICES, PANEL_FORMAT, actionsOf, parsePanel, signalsOf, type PanelParse, type WheelEl } from '../src/lib/designer/panel.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { wheelForm, wheelHit, wheelKeyNeed, wheelLayout, wheelStep } from '../src/lib/designer/wheel.ts';
import wheels from '../src/lib/designer/builtins/panels/wheels.ts';
import { PANEL_FILES } from '../src/lib/designer/builtins/panels.gen.ts';

const doc = (elements: unknown[]) => ({ format: PANEL_FORMAT, version: 1, name: 'Test', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements });
function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const slice = (label: string, action = 'emote_wave') => ({ label, action });
const close = (a: number, b: number) => Math.abs(a - b) < 1e-6;

test('layout: the first key at the top, the rest clockwise, all on the ring', () => {
  const l = wheelLayout(4, 200, 200);
  assert.equal(l.keys.length, 4);
  assert.ok(close(l.keys[0].x, 100) && l.keys[0].y < 100, 'top');
  assert.ok(l.keys[1].x > 100 && close(l.keys[1].y, 100), 'right');
  assert.ok(close(l.keys[2].x, 100) && l.keys[2].y > 100, 'bottom');
  assert.ok(l.keys[3].x < 100, 'left');
  for (const k of l.keys) assert.ok(close(Math.hypot(k.x - l.cx, k.y - l.cy), l.ring));
  // Keys stay inside the wheel and the hub inside the keys.
  assert.ok(l.ring + l.key / 2 <= l.r + 1e-9);
  assert.ok(l.hub < l.ring - l.key / 2);
});

test('layout: neighbouring keys do not overlap, from 2 to 12 slices', () => {
  for (let n = 2; n <= 12; n++) {
    const l = wheelLayout(n, 300, 300);
    const [a, b] = [l.keys[0], l.keys[1]];
    // Round keys: apart when their centres are a diameter apart.
    assert.ok(Math.hypot(a.x - b.x, a.y - b.y) >= l.key - 1e-9, `n=${n}`);
  }
});

test('hit test: the slice by angle, nothing in the hub or outside the wheel', () => {
  assert.equal(wheelHit(4, 200, 200, 100, 10), 0);
  assert.equal(wheelHit(4, 200, 200, 190, 100), 1);
  assert.equal(wheelHit(4, 200, 200, 100, 190), 2);
  assert.equal(wheelHit(4, 200, 200, 10, 100), 3);
  assert.equal(wheelHit(8, 200, 200, 100 + 60, 100 - 60), 1);
  assert.equal(wheelHit(4, 200, 200, 100, 100), null);
  assert.equal(wheelHit(4, 200, 200, 2, 2), null);
});

test('arrow keys go round', () => {
  assert.equal(wheelStep(0, 6, 'ArrowRight'), 1);
  assert.equal(wheelStep(5, 6, 'ArrowDown'), 0);
  assert.equal(wheelStep(0, 6, 'ArrowLeft'), 5);
  assert.equal(wheelStep(3, 6, 'Home'), 0);
  assert.equal(wheelStep(3, 6, 'End'), 5);
  assert.equal(wheelStep(3, 6, 'Enter'), null);
});

test('schema: 2 to 12 slices kept, one is not a wheel, past 12 is cut', () => {
  const two = ok(parsePanel(doc([{ kind: 'wheel', at: [0, 0, 12, 24], items: [slice('Wave'), slice('Salute', 'emote_salute')] }])));
  assert.equal((two.panel.elements[0] as WheelEl).items.length, 2);
  const one = ok(parsePanel(doc([{ kind: 'wheel', at: [0, 0, 12, 24], items: [slice('Wave')] }])));
  assert.equal(one.panel.elements.length, 0);
  const many = ok(parsePanel(doc([{ kind: 'wheel', at: [0, 0, 12, 24], items: Array.from({ length: 15 }, (_, i) => slice(`E${i}`)) }])));
  assert.equal((many.panel.elements[0] as WheelEl).items.length, MAX_SLICES);
});

test('schema: a dangerous slice is removed from an import, the rest of the wheel stays', () => {
  const r = ok(parsePanel(doc([{ kind: 'wheel', at: [0, 0, 12, 24], items: [slice('Wave'), { label: 'Lights', action: 'v_self_destruct' }, slice('Salute', 'emote_salute')] }])));
  const el = r.panel.elements[0] as WheelEl;
  assert.deepEqual(el.items.map((c) => c.action), ['emote_wave', 'emote_salute']);
  assert.equal(r.removed.length, 1);
  assert.equal(r.removed[0].action, 'v_self_destruct');
});

test('every slice is an action of the element; its rules are signals the panel reads', () => {
  const r = ok(parsePanel(doc([{ kind: 'wheel', at: [0, 0, 12, 24], items: [{ label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } }, slice('Wave')] }])));
  assert.deepEqual(actionsOf(r.panel.elements[0]).map((a) => a.action), ['v_lights', 'emote_wave']);
  assert.deepEqual(signalsOf(r.panel), ['control.lights']);
});

test('touch check measures a slice key, not the whole wheel', () => {
  const p = { elements: [{ kind: 'wheel', at: [0, 0, 24, 24], items: Array.from({ length: 12 }, () => ({})) }] };
  assert.equal(touchIssues(p, 400).length, 0);
  const small = touchIssues(p, 100);
  assert.equal(small.length, 1);
  const f = wheelForm(p.elements[0].items, 100, 100);
  assert.equal(small[0].w, Math.floor(f.form === 'ring' ? f.ring.key : f.w));
});

const names = (...l: string[]) => l.map((label) => ({ label }));

test('form: the ring while every key has room for its name, else a grid of larger keys', () => {
  const emotes = names('Wave', 'Salute', 'Point', 'Come', 'Agree', 'Disagree', 'Wait', 'Cheer');
  // A key holds its longest name at 11 px and is 44 px at least; a wider face needs more.
  assert.ok(wheelKeyNeed(names('Go', 'Up')) === 44);
  assert.ok(wheelKeyNeed(emotes, 1.22) > wheelKeyNeed(emotes, 1));
  assert.ok(wheelKeyNeed([{ label: 'Go', when: {} }]) > wheelKeyNeed(names('Go')), 'a key that lights says ACTIVE');
  // Large: the ring.
  assert.equal(wheelForm(emotes, 420, 420).form, 'ring');
  // A narrow column, a low strip and a small square: a grid, every key larger than the ring's would be.
  for (const [w, h] of [[160, 1200], [360, 170], [195, 280]] as const) {
    const f = wheelForm(emotes, w, h);
    assert.equal(f.form, 'grid', `${w}x${h}`);
    if (f.form !== 'grid') continue;
    assert.ok(f.cols * f.rows >= emotes.length);
    assert.ok(Math.min(f.w, f.h) > wheelLayout(8, w, h).key);
    assert.ok(Math.min(f.w, f.h) >= 44, `${w}x${h}: ${f.w} by ${f.h}`);
  }
  // Where a grid is no better, the ring stays.
  assert.equal(wheelForm(names(...Array.from({ length: 12 }, (_, i) => `Key${i}`)), 40, 40).form, 'ring');
});

test('built-in wheels: listed, parse clean, emotes stateless and the ship wheel lit by state', () => {
  assert.ok(PANEL_FILES.some((g) => g.id === 'wheels'));
  for (const [id, panel] of Object.entries(wheels.panels)) {
    const r = ok(parsePanel(panel, { source: 'stored' }));
    assert.deepEqual(r.issues, [], id);
    assert.equal(r.panel.elements[0].kind, 'wheel', id);
  }
  const emotes = wheels.panels['builtin-emote-wheel'].elements[0] as WheelEl;
  assert.ok(emotes.items.every((c) => !c.when && c.action.startsWith('emote_')));
  const ship = wheels.panels['builtin-ship-wheel'].elements[0] as WheelEl;
  assert.ok(ship.items.every((c) => c.when));
});
