// The cockpit's damage flash (src/lib/cockpit/damageFlash.ts): a fall of 3 points or more
// flashes the part lost, the hull going under 25 % blinks once, and baselines flash nothing (the
// first frame, a ship or seat change, stale to fresh, a replay seek). Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DAMAGE_DROP, DamageTracker, FLICKER_GAP_MS, FLICKER_STEP_MS, HULL_CRITICAL, HULL_CRITICAL_OFF, HULL_FLICKERS, damageLoss, hullCritical, hullTurnsCritical, isBaseline, type GaugeSample } from '../src/lib/cockpit/damageFlash.ts';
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
  // Hysteresis: once critical, it holds until 30 %.
  assert.equal(HULL_CRITICAL_OFF, 0.3);
  assert.equal(hullCritical(0.29, true), true);
  assert.equal(hullCritical(0.3, true), false);
});

test('damage flash: the blink is at most 3 flashes a second (WCAG 2.3.1)', () => {
  assert.equal(FLICKER_STEP_MS, 170);
  // One flash is a bright step and a dim step.
  assert.ok(1000 / (2 * FLICKER_STEP_MS) <= 3);
  assert.equal(FLICKER_GAP_MS, 2000);
});

test('damage flash: a hull hovering at 25 % blinks once and keeps a steady critical colour', () => {
  const t = new DamageTracker(true);
  const views = [0.26, 0.24, 0.26, 0.24, 0.27, 0.24].map((v) => t.push(at(v)));
  assert.deepEqual(views.map((v) => v.flicker), [0, 1, 1, 1, 1, 1]);
  assert.deepEqual(views.map((v) => v.critical), [false, true, true, true, true, true]);
  // Back at 30 %: off and re-armed, but a fall within 2 s of the last blink does not blink.
  const off = t.push(at(0.3));
  assert.equal(off.critical, false);
  assert.equal(t.push(at(0.2)).flicker, 1);
  assert.equal(t.push(at(0.2)).critical, true);
  // Off again, and this time 2 s after the last blink: a second blink.
  const u = new DamageTracker(true);
  u.push(at(0.5, { at: 0 }));
  assert.equal(u.push(at(0.2, { at: 100 })).flicker, 1);
  u.push(at(0.35, { at: 1000 }));
  assert.equal(u.push(at(0.2, { at: 2099 })).flicker, 1);
  u.push(at(0.35, { at: 2200 }));
  assert.equal(u.push(at(0.2, { at: 2300 })).flicker, 2);
});

test('damage flash: non-finite and sentinel values are no value in every path', () => {
  for (const bad of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY, -1, 1e30]) {
    assert.equal(damageLoss(at(0.8), at(bad)), null, `next ${bad}`);
    assert.equal(damageLoss(at(bad), at(0.2)), null, `prev ${bad}`);
    assert.equal(hullTurnsCritical(at(bad), at(0.1)), false, `prev ${bad}`);
    assert.equal(hullTurnsCritical(at(0.9), at(bad)), false, `next ${bad}`);
    assert.equal(hullCritical(bad), false, `${bad}`);
    assert.equal(hullCritical(bad, true), false, `${bad} held`);
    // In the tracker: no flash, no blink, not critical; the frame after is a baseline.
    const t = new DamageTracker(true);
    t.push(at(0.9));
    const v = t.push(at(bad));
    assert.deepEqual([v.n, v.flicker, v.critical], [0, 0, false], `tracker ${bad}`);
    const w = t.push(at(0.1));
    assert.deepEqual([w.n, w.flicker, w.critical], [0, 0, true], `after ${bad}`);
  }
  // Above 1 (but plausible) is clamped: 1.2 -> 0.5 is a loss from full.
  assert.deepEqual(damageLoss(at(1.2), at(0.5)), { from: 1, to: 0.5 });
});

test('damage flash: the tracker counts flashes and blinks, a re-render or reset adds none', () => {
  const t = new DamageTracker(true);
  const a = at(0.6);
  assert.deepEqual(t.push(a), { loss: null, n: 0, flicker: 0, critical: false });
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
  // A small hit stays readable: at least 6px wide, inside the bar, and a brief glow: a ring layer
  // whose shadow is drawn once and fades by opacity (animating box-shadow repainted every frame).
  assert.match(src, /width: max\(\{[^}]+\}%, 6px\)/);
  assert.match(src, /left: min\(\{[^}]+\}%, 100% - 6px\)/);
  assert.doesNotMatch(src, /boxShadow/);
  assert.match(src, /\.gauge-ring \{[^}]*box-shadow:[^}]*animation: gauge-lost 500ms linear 1 both;/);
  assert.match(src, /prefers-reduced-motion: reduce\)[\s\S]*\.gauge-ring \{\s*display: none;/);
});
