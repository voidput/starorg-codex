// When a shield face recharges (lib/designer/shieldRecharge.ts, the `shield` element): the words
// for each state, where the numbers go and when a ring is too small, and what a file may say.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FACE_SLOTS, RECHARGE_SIGNALS, rechargeOf, rechargeSpots, showsRecharge } from '../src/lib/designer/shieldRecharge.ts';
import { PANEL_FORMAT, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { faceArcs } from '../src/lib/overlay/graphic.ts';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';

const st = (key: string) => ({ key, on: null, pending: false, caution: false });
const NA = { special: 'na' };
const of = (values: Record<string, unknown>, n = 4) => rechargeOf({ version: 9, seq: 1, at_ms: 1, values } as unknown as TelemetrySignals, n);

test('each face in its own words: exact, at least, an estimate, waiting, nothing', () => {
  const got = of({
    'ship.face1.recharge': st('counting'), 'ship.face1.recharge_in': 8,
    'ship.face2.recharge': st('at_least'), 'ship.face2.recharge_in': 19,
    'ship.face3.recharge': st('estimate'), 'ship.face3.recharge_in': 12,
    'ship.face4.recharge': st('waiting'), 'ship.face4.recharge_in': NA,
    'ship.face5.recharge': st('none'), 'ship.face5.recharge_in': NA,
    'ship.face6.recharge': NA, 'ship.face6.recharge_in': NA,
  }, 8);
  assert.deepEqual(got.map((x) => x?.short ?? null), ['8s', '19+', '~12', '...', null, null, null, null]);
  assert.deepEqual(got.slice(0, 4).map((x) => x!.long), ['recharges in 8 s', 'recharges in at least 19 s', 'recharges in at least about 12 s', 'waiting to recharge']);
});

test('no number is made up: without a value, a ship or a stream there is none', () => {
  assert.deepEqual(of({ 'ship.face1.recharge': st('counting'), 'ship.face1.recharge_in': NA }, 1), [null]);
  assert.deepEqual(of({ 'ship.face1.recharge': { special: 'no_ship' }, 'ship.face1.recharge_in': { special: 'no_ship' } }, 1), [null]);
  assert.deepEqual(of({ 'ship.face1.recharge': st('something_new'), 'ship.face1.recharge_in': 5 }, 1), [null]);
  assert.deepEqual(rechargeOf(null, 2), [null, null]);
});

test('every state of the catalogue has words', () => {
  for (const id of RECHARGE_SIGNALS) assert.ok(signalDef(id), id);
  const def = signalDef('ship.face1.recharge')!;
  assert.ok(def.kind.t === 'state');
  for (const key of def.kind.keys) {
    const [x] = of({ 'ship.face1.recharge': st(key), 'ship.face1.recharge_in': 5 }, 1);
    assert.equal(x === null, key === 'none', key);
  }
});

test('the numbers stand inside the ring beside their own arc, apart from each other', () => {
  for (let n = 1; n <= FACE_SLOTS; n++) {
    const spots = rechargeSpots(n, faceArcs(n).map((a) => a.mid), 200)!;
    // "10s" and "19+": the widest, 1.8 em.
    const half = { w: (spots.size * 1.8) / 2, h: (spots.size * 0.75) / 2 };
    spots.at.forEach(([x, y], i) => {
      const out = Math.hypot(Math.abs(x - 50) + half.w, Math.abs(y - 50));
      assert.ok(out <= 36, `${n} faces, ${i}: ${out}`);
      for (const [a, b] of spots.at.slice(i + 1)) assert.ok(Math.abs(a - x) >= half.w * 2 || Math.abs(b - y) >= half.h * 2, `${n} faces: numbers overlap`);
    });
  }
  assert.deepEqual(rechargeSpots(1, [0], 200)!.at, [[50, 50]]);
});

test('a ring too small for 11 px type stays plain', () => {
  assert.equal(rechargeSpots(4, [0, 180, 270, 90], 73), null);
  assert.ok(rechargeSpots(4, [0, 180, 270, 90], 74));
  assert.ok(rechargeSpots(1, [0], 44));
  assert.equal(rechargeSpots(4, [0, 180, 270, 90], 0), null, 'not measured yet');
  assert.equal(rechargeSpots(8, [], 500), null, 'more faces than signals');
});

test('shown unless the file says no, and then its signals are not asked for', () => {
  const panel = (extra: object) => {
    const p = parsePanel({ format: PANEL_FORMAT, version: 1, id: 'x', name: 'X', grid: { columns: 24, rows: 24 }, elements: [{ kind: 'shield', at: [0, 0, 12, 12], signal: 'ship.shield.faces', ...extra }] });
    assert.ok(p.ok, JSON.stringify(p));
    return p.panel;
  };
  const el = (extra: object) => panel(extra).elements[0]!;
  assert.deepEqual(signalsOf(panel({})), ['ship.shield.faces', ...RECHARGE_SIGNALS]);
  assert.deepEqual(signalsOf(panel({ recharge: false })), ['ship.shield.faces']);
  assert.equal((el({ recharge: false }) as { recharge?: boolean }).recharge, false);
  assert.deepEqual(signalsOf(panel({ recharge: true })), signalsOf(panel({})));
  for (const odd of ['no', 0]) assert.equal('recharge' in el({ recharge: odd }), false);
  assert.equal(showsRecharge({ signal: 'ship.shield.faces' }), true);
  assert.equal(showsRecharge({ signal: 'something.else' as string }), false);
});
