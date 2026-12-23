// A quantum jump's speed for the cockpit (lib/cockpit/qtSpeed.ts): read, derived from the
// remaining distance, or distance over ETA; resets; the K km/s text. Synthetic frames.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { QtSpeedMeter, qtSpeedText, type QtSpeedSample } from '../src/lib/cockpit/qtSpeed.ts';

const at = (seq: number, t_ms: number, distance_m: number | null, more: Partial<QtSpeedSample> = {}): QtSpeedSample => ({ seq, t_ms, state: 'traveling', distance_m, eta_s: null, destination: 'Mock Station', speed: 220, ...more });

test('derived from the fall of the remaining distance, marked est.', () => {
  const m = new QtSpeedMeter();
  // 200,000 km/s = 2e8 m/s: 2e7 m every 100 ms.
  let out = null;
  for (let i = 0; i < 20; i++) out = m.push(at(i, i * 100, 1e12 - i * 2e7));
  assert.ok(out && out.est);
  assert.ok(Math.abs(out!.mps - 2e8) / 2e8 < 1e-9, String(out!.mps));
});

test('a missing or repeated frame barely moves it; never negative', () => {
  const m = new QtSpeedMeter();
  let out = null;
  for (let i = 0; i < 20; i++) {
    if (i === 7) continue; // missing
    out = m.push(at(i, i * 100, 1e12 - i * 2e7));
    if (i === 9) out = m.push(at(i, i * 100, 1e12 - i * 2e7)); // the same frame again
  }
  assert.ok(Math.abs(out!.mps - 2e8) / 2e8 < 1e-6);
  // A repeated distance (the game updated it late): still about the same.
  const late = m.push(at(20, 2000, 1e12 - 19 * 2e7));
  assert.ok(late!.mps > 1.5e8 && late!.mps < 2.2e8, String(late!.mps));
  // Standing still at the end: 0, never below.
  const s = new QtSpeedMeter();
  for (let i = 0; i < 10; i++) out = s.push(at(i, i * 100, 5000));
  assert.equal(out!.mps, 0);
});

test('before two samples: distance over ETA; nothing without either', () => {
  const m = new QtSpeedMeter();
  assert.deepEqual(m.push(at(1, 0, 4e9, { eta_s: 20 })), { mps: 2e8, est: true });
  assert.equal(new QtSpeedMeter().push(at(1, 0, null)), null);
});

test('a jump speed in the frame is read as it is', () => {
  const m = new QtSpeedMeter();
  assert.deepEqual(m.push(at(1, 0, null, { speed: 1.5e8 })), { mps: 1.5e8, est: false });
});

test('starts over when the jump ends, the target changes, the distance grows or frames pause', () => {
  const m = new QtSpeedMeter();
  for (let i = 0; i < 10; i++) m.push(at(i, i * 100, 1e12 - i * 2e7));
  assert.equal(m.push(at(10, 1000, 1e12, { state: 'cooldown' })), null);
  // A new jump: only one sample, no ETA yet.
  assert.equal(m.push(at(11, 1100, 5e11)), null);
  for (let i = 12; i < 20; i++) m.push(at(i, i * 100, 5e11 - (i - 11) * 1e6));
  // Another destination: the old samples go.
  assert.equal(m.push(at(20, 2000, 9e11, { destination: 'Elsewhere' })), null);
  // A pause over 3 s: the window starts over.
  assert.equal(m.push(at(21, 9000, 8e11, { destination: 'Elsewhere' })), null);
  // The distance grows (a new route): starts over.
  m.push(at(22, 9100, 7.9e11, { destination: 'Elsewhere' }));
  assert.equal(m.push(at(23, 9200, 9.5e11, { destination: 'Elsewhere' })), null);
});

test('the text: K km/s, km/s, m/s', () => {
  assert.deepEqual(qtSpeedText(2.12e8), { value: '212K', unit: 'km/s' });
  assert.deepEqual(qtSpeedText(2.4e6), { value: '2.4K', unit: 'km/s' });
  assert.deepEqual(qtSpeedText(9.996e5), { value: '1.0K', unit: 'km/s' });
  assert.deepEqual(qtSpeedText(6.4e5), { value: '640', unit: 'km/s' });
  assert.deepEqual(qtSpeedText(4200), { value: '4.2', unit: 'km/s' });
  assert.deepEqual(qtSpeedText(850), { value: '850', unit: 'm/s' });
  assert.deepEqual(qtSpeedText(-3), { value: '0', unit: 'm/s' });
});

test('no new distance: old points expire against the frame clock, the number does not freeze', () => {
  const m = new QtSpeedMeter();
  let out = null;
  for (let i = 0; i < 20; i++) out = m.push(at(i, i * 100, 1e12 - i * 2e7));
  assert.ok(out && out.mps > 0);
  // Frames keep coming without a distance: gone once the window has passed.
  for (let i = 20; i < 45; i++) out = m.push(at(i, i * 100, null));
  assert.equal(out, null);
});

test('implausible values are not shown: above light speed, or a 10x jump', () => {
  // A remaining distance falling faster than light: nothing (no ETA to fall back on).
  const m = new QtSpeedMeter();
  let out = null;
  for (let i = 0; i < 10; i++) out = m.push(at(i, i * 100, 1e13 - i * 1e8));
  assert.equal(out, null);
  // A read speed above light speed: not shown either.
  assert.equal(new QtSpeedMeter().push(at(1, 0, null, { speed: 4e8 })), null);
  // A steady 2e7 m/s, then one glitched distance: that frame falls back to distance / ETA.
  const g = new QtSpeedMeter();
  for (let i = 0; i < 20; i++) out = g.push(at(i, i * 100, 1e12 - i * 2e6, { eta_s: (1e12 - i * 2e6) / 2e7 }));
  assert.ok(Math.abs(out!.mps - 2e7) / 2e7 < 1e-6);
  out = g.push(at(20, 2000, 1e12 - 19 * 2e6 - 2e9, { eta_s: (1e12 - 40e6) / 2e7 }));
  assert.ok(out && Math.abs(out.mps - 2e7) / 2e7 < 0.05, String(out?.mps));
});
