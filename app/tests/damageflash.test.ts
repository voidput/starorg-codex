// The cockpit's damage flash (src/lib/cockpit/damageFlash.ts): a fall of 3 points or more
// flashes the part lost, the hull going under 25 % blinks once, and baselines flash nothing (the
// first frame, a ship or seat change, stale to fresh, a replay seek). Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DAMAGE_DROP, DamageTracker, HULL_CRITICAL, HULL_FLICKERS, damageLoss, hullCritical, hullTurnsCritical, isBaseline, type GaugeSample } from '../src/lib/cockpit/damageFlash.ts';
import { HIT_DROP } from '../src/lib/overlay/graphic.ts';

let seq = 0;
const at = (value: number | null, o: Partial<GaugeSample> = {}): GaugeSample => ({ value, key: 'ANVL_Arrow|Pilot|', stale: false, seq: ++seq, at: seq * 100, replay: null, ...o });

test('damage flash: the same drop as the overlay shield hit', () => {
  assert.equal(DAMAGE_DROP, HIT_DROP);
  assert.equal(DAMAGE_DROP, 0.03);
});

test('damage flash: 2.9 points nothing, 3 a flash, a rise nothing, first frame nothing', () => {
  assert.equal(damageLoss(at(0.8), at(0.771)), null);
  assert.deepEqual(damageLoss(at(0.8), at(0.77)), { from: 0.8, to: 0.77 });
  // Float noise does not hide a drop of exactly 3 points.
  for (const [a, b] of [[0.56, 0.53], [0.33, 0.3], [1, 0.97], [0.07, 0.04]]) assert.ok(damageLoss(at(a), at(b)), `${a} -> ${b}`);
  assert.equal(damageLoss(at(0.5), at(0.9)), null);
  assert.equal(damageLoss(null, at(0.2)), null);
  // No value on either side: nothing.
  assert.equal(damageLoss(at(null), at(0.2)), null);
  assert.equal(damageLoss(at(0.8), at(null)), null);
});

test('damage flash: a ship or seat change, stale to fresh and a recording change are baselines', () => {
  assert.equal(damageLoss(at(0.9), at(0.4, { key: 'RSI_Aurora|Pilot|' })), null);
  assert.equal(damageLoss(at(0.9), at(0.4, { key: 'ANVL_Arrow|Turret|' })), null);
  assert.equal(damageLoss(at(0.9, { stale: true }), at(0.4)), null);
  assert.equal(damageLoss(at(0.9), at(0.4, { replay: { pos: 0, speed: 1 } })), null);
  assert.equal(damageLoss(at(0.9, { key: 'a|b|one.rec' }), at(0.4, { key: 'a|b|two.rec' })), null);
});

test('damage flash: a replay seek is a baseline, playing on is not', () => {
  const play = (pos: number, t: number, speed = 1): Partial<GaugeSample> => ({ at: t, replay: { pos, speed } });
  // Playing: 100 ms later, 100 ms on (or 1.6 s at 16x).
  assert.ok(damageLoss(at(0.9, play(10_000, 1000)), at(0.8, play(10_100, 1100))));
  assert.ok(damageLoss(at(0.9, play(10_000, 1000, 16)), at(0.8, play(11_600, 1100, 16))));
  // Back, or far ahead: a seek.
  assert.equal(damageLoss(at(0.9, play(10_000, 1000)), at(0.4, play(2_000, 1100))), null);
  assert.equal(damageLoss(at(0.9, play(10_000, 1000)), at(0.4, play(60_000, 1100))), null);
  assert.equal(isBaseline(at(0.9, play(10_000, 1000)), at(0.4, play(60_000, 1100))), true);
});

test('damage flash: the hull under 25 % blinks once on the way down, keeps the colour', () => {
  assert.equal(HULL_CRITICAL, 0.25);
  assert.equal(HULL_FLICKERS, 6);
  assert.equal(hullTurnsCritical(at(0.3), at(0.2)), true);
  assert.equal(hullTurnsCritical(at(0.25), at(0.24)), true);
  assert.equal(hullTurnsCritical(at(0.2), at(0.1)), false);
  assert.equal(hullTurnsCritical(null, at(0.1)), false);
  assert.equal(hullTurnsCritical(at(0.9), at(0.1, { key: 'other|Pilot|' })), false);
  assert.equal(hullCritical(0.249), true);
  assert.equal(hullCritical(0.25), false);
  assert.equal(hullCritical(null), false);
});

test('damage flash: the tracker counts flashes and blinks, a re-render or reset adds none', () => {
  const t = new DamageTracker(true);
  const a = at(0.6);
  assert.deepEqual(t.push(a), { loss: null, n: 0, flicker: 0 });
  const b = at(0.27);
  const v = t.push(b);
  assert.equal(v.n, 1);
  assert.deepEqual(v.loss, { from: 0.6, to: 0.27 });
  // The same frame again: no new flash.
  assert.equal(t.push(b).n, 1);
  const c = t.push(at(0.2));
  assert.equal(c.n, 2);
  assert.equal(c.flicker, 1);
  // A rise: nothing new.
  assert.equal(t.push(at(0.9)).n, 2);
  // Standby in between: the next frame is the first again.
  t.reset();
  assert.equal(t.push(at(0.1)).flicker, 1);
  assert.equal(t.push(at(0.05)).n, 3);
  // Shields: no blink.
  const s = new DamageTracker();
  s.push(at(0.3));
  assert.equal(s.push(at(0.1)).flicker, 0);
});

test('damage flash: the gauge animates once and not under reduced motion', () => {
  const src = readFileSync(new URL('../src/components/telemetry/BigGauge.svelte', import.meta.url), 'utf8');
  assert.doesNotMatch(src, /infinite/);
  assert.match(src, /animation: gauge-lost 500ms linear 1 both;/);
  assert.match(src, /prefers-reduced-motion: reduce\)[\s\S]*\.gauge-lost \{\s*display: none;/);
  assert.match(src, /iterations: HULL_FLICKERS \/ 2/);
  assert.match(src, /matchMedia\('\(prefers-reduced-motion: reduce\)'\)\.matches\) return;/);
});
