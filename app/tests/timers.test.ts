// The Timers page's words (src/lib/timers.ts) and the mock's cycle maths against the Rust sample
// (contract/timers.rs). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { MAX_OFFSET_S, RETRY_MS, agoText, askAgainIn, clockLeft, countdownState, countdownText, hangarLine, nextLight, offsetText, parseMinutes, parseOffset, timingText, vaultLine } from '../src/lib/timers.ts';
import { hangarAt } from '../src/lib/contract/mock-timers.ts';
import samples from '../src/lib/contract/samples.gen.json' with { type: 'json' };
import type { CountdownView, TimersView } from '../src/lib/contract/timers.ts';

const got = samples.timers_get as unknown as TimersView;
const changed = samples.timers_change as unknown as TimersView;
const MIN = 60_000;

test('time left reads as a clock, rounded up to the second', () => {
  assert.equal(clockLeft(0), '0:00');
  assert.equal(clockLeft(-5), '0:00');
  assert.equal(clockLeft(1), '0:01');
  assert.equal(clockLeft(59_001), '1:00');
  assert.equal(clockLeft(4 * MIN + 9_000), '4:09');
  assert.equal(clockLeft(64 * MIN + 9_000), '1:04:09');
});

test('how long ago, in words', () => {
  assert.equal(agoText(30_000), 'just now');
  assert.equal(agoText(12 * MIN), '12 min ago');
  assert.equal(agoText(3 * 60 * MIN + 5 * MIN), '3 h 5 min ago');
  assert.equal(agoText(2 * 60 * MIN), '2 h ago');
  assert.equal(agoText(24 * 60 * MIN), '1 day ago');
  assert.equal(agoText(50 * 60 * MIN), '2 days ago');
});

test('an offset is signed and whole', () => {
  assert.equal(offsetText(30), '+30 s');
  assert.equal(offsetText(0), '+0 s');
  assert.equal(offsetText(-3725), '-1 h 2 min 5 s');
  assert.equal(offsetText(120), '+2 min');
  assert.equal(MAX_OFFSET_S, 5550);
  assert.equal(parseOffset(' +30 ', MAX_OFFSET_S), 30);
  assert.equal(parseOffset('-90', MAX_OFFSET_S), -90);
  for (const bad of ['', '1.5', 'abc', '5551', '-5551', '+']) assert.equal(parseOffset(bad, MAX_OFFSET_S), null, bad);
  assert.equal(parseMinutes('15', 1, 600), 15);
  for (const bad of ['0', '601', '-1', '2.5', 'x']) assert.equal(parseMinutes(bad, 1, 600), null, bad);
});

test('the page always says where the hangar timing comes from and how old it is', () => {
  const built = got.hangar.timing;
  assert.equal(built.source, 'built_in');
  assert.match(timingText(built, got.now_ms), /^From the values built into this version \(patch \d+\.\d+(\.\d+)?, read \d{4}-\d\d-\d\d\)\.$/);
  const fix = changed.hangar.timing;
  assert.equal(fix.source, 'just_opened');
  assert.notEqual(fix.set_at_ms, null);
  assert.match(timingText(fix, fix.set_at_ms! + 5 * MIN), /^Corrected by hand 5 min ago: you said the doors just opened\. Based on the values built/);
  assert.match(timingText({ ...fix, source: 'offset', offset_s: -45 }, fix.set_at_ms!), /you set an offset of -45 s/);
});

test('the sample reads: hangar open, the next light, a running countdown and the vault door', () => {
  assert.equal(got.hangar.lights.length, 5);
  assert.match(hangarLine(got, got.now_ms), /^(Open: the doors close|Closed: the doors open) in \d/);
  assert.equal(nextLight(got, got.now_ms), got.refresh_at_ms);
  assert.equal(vaultLine(got, got.now_ms), null);
  assert.match(vaultLine(changed, changed.now_ms) ?? '', /^Open: closes in 0:30$/);
  const crypt = changed.countdowns.find((c) => c.id === 'ruin-crypt')!;
  assert.equal(countdownState(crypt, changed.now_ms), 'running');
  assert.equal(countdownText(crypt, changed.now_ms), '29:30 left');
  assert.equal(countdownText(crypt, crypt.ends_at_ms!), 'Ready');
  const hole = got.countdowns.find((c) => c.implodes)!;
  assert.equal(countdownText(hole, 0), '2 h');
  const done: CountdownView = { ...hole, ends_at_ms: 1 };
  assert.equal(countdownText(done, 2), 'Imploded');
  assert.ok(got.countdowns.every((c) => !c.own && c.ends_at_ms === null));
  assert.deepEqual(got.alert_kinds.map((k) => k.id), ['hangar_opening_soon', 'hangar_open', 'hangar_closing', 'hangar_closed', 'zone_timer_soon', 'zone_timer_done', 'vault_open']);
  assert.deepEqual({ ...got.alerts }, { hangar: false, zone: false, vault: false, opening_lead_min: 5, closing_lead_min: 5 });
});

test('the mock works out the hangars as Rust does', () => {
  for (const v of [got, changed]) {
    const h = hangarAt(v.hangar.timing.offset_s, v.now_ms);
    assert.equal(h.open, v.hangar.open);
    assert.equal(h.changes, v.hangar.changes_at_ms);
    assert.deepEqual(h.lights, v.hangar.lights);
    assert.deepEqual(h.lightChanges, v.hangar.light_changes_at_ms);
  }
  // Every 7 minutes over a cycle and a bit: the lights only ever count down while open, up while closed.
  const start = got.now_ms;
  for (let t = start; t < start + 200 * MIN; t += 7 * MIN) {
    const h = hangarAt(0, t);
    assert.equal(h.lights.length, 5);
    assert.ok(h.changes > t && h.lightChanges.every((c) => c > t));
    if (h.open) assert.ok(!h.lights.includes('red'));
  }
});

test('the page asks again when the answer runs out, and soon after a read that failed', () => {
  assert.equal(askAgainIn(null, 1000, false), null);
  assert.equal(askAgainIn(61_000, 1000, false), 60_050);
  assert.equal(askAgainIn(500, 1000, false), 250, 'run out already');
  // The read at the moment it ran out failed: tried again, not at once and not never.
  assert.equal(askAgainIn(500, 1000, true), RETRY_MS);
  assert.equal(askAgainIn(null, 1000, true), RETRY_MS);
});
