// The radial wheel element: layout, hit test, arrow keys (src/lib/designer/wheel.ts), its schema,
// touch check and the built-in wheel panels (docs/plans/specs/radial-wheel.md). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import '../src/lib/designer/wheelMenu.ts';
import { MAX_SLICES, PANEL_FORMAT, actionsOf, parsePanel, signalsOf, type PanelParse, type WheelEl } from '../src/lib/designer/panel.ts';
import { touchIssues } from '../src/lib/designer/shapes.ts';
import { WHEEL_CORNERS, wheelFace, wheelForm, wheelHit, wheelRing, wheelStep, wheelTouch, wheelUnrolled } from '../src/lib/designer/wheel.ts';
import wheels from '../src/lib/designer/builtins/panels/wheels.ts';
import { PANEL_FILES } from '../src/lib/designer/builtins/panels.gen.ts';

const doc = (elements: unknown[]) => ({ format: PANEL_FORMAT, version: 1, name: 'Test', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements });
function ok(r: PanelParse): Extract<PanelParse, { ok: true }> {
  assert.ok(r.ok, r.ok ? '' : r.error);
  return r as Extract<PanelParse, { ok: true }>;
}
const slice = (label: string, action = 'emote_wave') => ({ label, action });

const ship8 = ['Flight', 'Guns', 'Scan', 'Quantum', 'Mining', 'Lights', 'Gear', 'Shields'].map((label) => ({ label, when: {}, icon: 'x' }));
const angleOf = (cx: number, cy: number, x: number, y: number) => {
  const a = Math.atan2(x - cx, cy - y);
  return a < 0 ? a + 2 * Math.PI : a;
};

test('ring: each key a sector, the first at the top, the rest clockwise, its face upright inside it', () => {
  for (let n = 2; n <= 12; n++) {
    const r = wheelRing(ship8.concat(ship8).slice(0, n), 420, 420);
    assert.equal(r.sectors.length, n);
    const step = (2 * Math.PI) / n;
    r.sectors.forEach((s, i) => {
      // Its touch centre on its middle, clockwise from the top.
      const a = angleOf(r.cx, r.cy, s.cx, s.cy);
      assert.ok(Math.abs(((a - i * step + 3 * Math.PI) % (2 * Math.PI)) - Math.PI) < 1e-3, `n=${n} key ${i} at ${a}`);
      // The face's room: in the key's box, and every corner of it on this key.
      const { x, y, w, h } = s.room;
      assert.ok(w > 0 && h > 0 && x >= 0 && y >= 0 && x + w <= s.box.w + 1e-6 && y + h <= s.box.h + 1e-6, `n=${n} key ${i} room`);
      for (const [px, py] of [[x, y], [x + w, y], [x, y + h], [x + w, y + h], [x + w / 2, y + h / 2]]) assert.equal(wheelHit(n, 420, 420, s.box.x + px, s.box.y + py), i, `n=${n} key ${i} room corner`);
      // Outside the hub, inside the wheel.
      assert.ok(s.ri > r.hub && s.ro <= r.r + 1e-9);
      for (const c of WHEEL_CORNERS) assert.match(s.shape[c], /^M [\d.-]+ [\d.-]+ .* Z$/);
    });
  }
});

test('ring: neighbours never overlap and the gap between them is even', () => {
  for (let n = 2; n <= 12; n++) {
    const r = wheelRing(Array.from({ length: n }, () => ({})), 300, 300);
    const step = (2 * Math.PI) / n;
    for (let i = 0; i < n; i++) {
      // Along the border of two keys: in the gap, on no key; along a key's middle: on it.
      for (const f of [0.45, 0.6, 0.8, 0.97]) {
        const rad = r.sectors[0]!.ri + (r.r - r.sectors[0]!.ri) * f;
        const border = (i + 0.5) * step;
        assert.equal(wheelHit(n, 300, 300, r.cx + rad * Math.sin(border), r.cy - rad * Math.cos(border)), null, `n=${n} border ${i}`);
        // Half the gap less a hair either side of the border: on the keys.
        const off = (r.gap / 2 + 0.3) / rad;
        assert.equal(wheelHit(n, 300, 300, r.cx + rad * Math.sin(border - off), r.cy - rad * Math.cos(border - off)), i, `n=${n} before border ${i}`);
        assert.equal(wheelHit(n, 300, 300, r.cx + rad * Math.sin(border + off), r.cy - rad * Math.cos(border + off)), (i + 1) % n, `n=${n} after border ${i}`);
      }
    }
  }
});

test('ring: 6 to 8 keys at a usual size give every key a 44 px touch and room for its name and ACTIVE', () => {
  for (const n of [6, 7, 8]) {
    const f = wheelForm(ship8.slice(0, n), 340, 340);
    assert.equal(f.form, 'ring', `n=${n}`);
    assert.ok(wheelTouch(f) >= 44, `n=${n}: ${wheelTouch(f)}`);
    // One face size for every key, so names are one size.
    assert.equal(new Set(f.sectors.map((s) => `${s.room.w}x${s.room.h}`)).size, 1);
  }
});

test('ring: 12 keys with icons may leave their names to the hub; without icons they never do', () => {
  const icons = Array.from({ length: 12 }, (_, i) => ({ label: `Key ${i}`, when: {}, icon: 'x' }));
  const quiet = wheelForm(icons, 330, 330);
  assert.equal(quiet.form, 'ring');
  assert.equal(quiet.names, false);
  assert.ok(wheelTouch(quiet) >= 44);
  const plain = wheelForm(icons.map(({ label }) => ({ label })), 330, 330);
  assert.ok(plain.form === 'unrolled' || plain.names === true);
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

test('touch check measures a key as drawn: its touch circle, not the whole wheel', () => {
  const p = { elements: [{ kind: 'wheel', at: [0, 0, 24, 24], items: Array.from({ length: 12 }, () => ({})) }] };
  assert.equal(touchIssues(p, 400).length, 0);
  const small = touchIssues(p, 100);
  assert.equal(small.length, 1);
  assert.equal(small[0].w, Math.floor(wheelTouch(wheelForm(p.elements[0].items, 100, 100)) + 1e-9));
});

const names = (...l: string[]) => l.map((label) => ({ label }));

test('form: the ring while every key has its touch and its name, else unrolled in ring order', () => {
  const emotes = names('Wave', 'Salute', 'Point', 'Come', 'Agree', 'Disagree', 'Wait', 'Cheer');
  assert.equal(wheelForm(emotes, 420, 420).form, 'ring');
  // A wider face needs more room: where the usual one keeps the ring, a wide one may unroll.
  assert.ok(wheelTouch(wheelForm(emotes, 300, 300, 1.4)) <= wheelTouch(wheelForm(emotes, 300, 300, 1)) + 1e-9 || wheelForm(emotes, 300, 300, 1.4).form === 'unrolled');
  // A narrow column, a low strip and a small square: unrolled, every key larger than the ring's would be.
  for (const [w, h] of [[160, 1200], [360, 170], [195, 280]] as const) {
    const f = wheelForm(emotes, w, h, 1, true);
    assert.equal(f.form, 'unrolled', `${w}x${h}`);
    if (f.form !== 'unrolled') continue;
    assert.ok(f.cols * f.rows >= emotes.length);
    assert.ok(wheelTouch(f) > wheelTouch(wheelRing(emotes, w, h)), `${w}x${h}`);
    assert.ok(wheelTouch(f) >= 44, `${w}x${h}: ${wheelTouch(f)}`);
    // Ring order is reading order, under the header.
    f.sectors.forEach((s, i) => {
      const [col, row] = [i % f.cols, Math.floor(i / f.cols)];
      if (col > 0) assert.ok(s.box.x > f.sectors[i - 1]!.box.x);
      if (row > 0) assert.ok(s.box.y > f.sectors[i - f.cols]!.box.y);
      assert.ok(s.box.y >= f.head - 1);
    });
  }
  // A header only with a name and room.
  assert.equal(wheelUnrolled(emotes, 360, 170, 1, false).head, 0);
  assert.ok(wheelUnrolled(emotes, 360, 170, 1, true).head > 0);
  // Where neither has room, the larger keys.
  const tiny = wheelForm(names(...Array.from({ length: 12 }, (_, i) => `Key${i}`)), 40, 40);
  assert.ok(wheelTouch(tiny) >= wheelTouch(wheelRing(names(...Array.from({ length: 12 }, (_, i) => `Key${i}`)), 40, 40)));
});

test('built-in wheels: listed, parse clean, emotes stateless and the ship wheel lit by state', () => {
  assert.ok(PANEL_FILES.some((g) => g.id === 'wheels'));
  for (const [id, panel] of Object.entries(wheels.panels)) {
    const r = ok(parsePanel(panel, { source: 'stored' }));
    assert.deepEqual(r.issues, [], id);
    assert.equal(r.panel.elements[0].kind, /-(pages|actions)-wheel$/.test(id) ? 'wheel_menu' : 'wheel', id);
  }
  const emotes = wheels.panels['builtin-emote-wheel'].elements[0] as WheelEl;
  assert.ok(emotes.items.every((c) => !c.when && c.action.startsWith('emote_')));
  const ship = wheels.panels['builtin-ship-wheel'].elements[0] as WheelEl;
  assert.ok(ship.items.every((c) => c.when));
});

test('face: a wide face where its names hold 11 px, else the plain one (a starorg ship wheel 5 wide on a phone)', () => {
  const ship = (wheels.panels['builtin-ship-wheel'].elements[0] as WheelEl).items.map((c) => ({ label: c.label, when: c.when, icon: 'x' }));
  const emotes = (wheels.panels['builtin-emote-wheel'].elements[0] as WheelEl).items.map((c) => ({ label: c.label, icon: 'x' }));
  // Measured in render-builtins: 136 by 262 (phone, 5x6) set Quantum and ACTIVE at 9.9 and 9.8 px in Orbitron (1.22).
  assert.equal(wheelFace(ship, 136, 262, 1.22, true), 1);
  // 154 by 364 (an upright phone, 12x6): Disagree at 10 px.
  assert.equal(wheelFace(emotes, 154, 364, 1.22, true), 1);
  // Room enough: the look's own face stays (171 by 262 and 216 by 326 drew 11 px and more).
  assert.equal(wheelFace(ship, 171, 262, 1.22, true), 1.22);
  assert.equal(wheelFace(emotes, 216, 326, 1.22, true), 1.22);
  assert.equal(wheelFace(ship, 420, 420, 1.22, true), 1.22);
  // A plain look is never touched.
  assert.equal(wheelFace(ship, 136, 262, 1, true), 1);
});

test('a ring of icons alone is not used where a slice must say what it sends', () => {
  const twelve = Array.from({ length: 12 }, (_, i) => ({ label: `Emote number ${i}`, icon: 'x' }));
  let quiet = 0;
  for (let s = 200; s <= 520; s += 10) {
    const f = wheelForm(twelve, s, s);
    const must = wheelForm(twelve.map((c, i) => ({ ...c, must: i === 3 })), s, s);
    if (f.names === false) quiet++;
    assert.notEqual(must.names, false, `${s}`);
  }
  assert.ok(quiet > 0, 'the icons alone are used at some size');
});
