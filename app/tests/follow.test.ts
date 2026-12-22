// "Follow what I'm doing" (src/lib/follow.ts) and the mock's context walk that drives it in the
// browser preview (`?context=`, src/lib/contract/mock-telemetry.ts). Synthetic frames only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DISPLAY_FOLLOW, FOLLOW_IDLE_MS, LIVE_FOLLOW, followShown, followStep, followTurnedOn, parseFollow, type FollowInput } from '../src/lib/follow.ts';
import { followPage, type FollowPage } from '../src/lib/followPage.ts';
import { DISPLAY_PAGES } from '../src/lib/display.ts';
import { PAGE_TABS } from '../src/lib/telemetry.ts';
import { CONTEXT_DEMO_STATES, CONTEXT_WALK, CONTEXT_WALK_S, applyContextDemo, contextStepAt, mockFrame } from '../src/lib/contract/mock-telemetry.ts';
import type { TelemetryEvent } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const template = (samples.telemetry_event_frame as TelemetryEvent).frame!.raw;
const ALL: FollowPage[] = ['foot', 'ship', 'ground', 'quantum', 'mining', 'salvage'];

const base: FollowInput = { on: true, context: 'ship', handled: 'foot', touchedAt: null, now: 100_000 };

test('the switch is off unless saved on', () => {
  assert.equal(parseFollow(null), false);
  assert.equal(parseFollow(''), false);
  assert.equal(parseFollow('0'), false);
  assert.equal(parseFollow('true'), false);
  assert.equal(parseFollow('1'), true);
});

test('every context has a page on the display and a tab on Live telemetry', () => {
  for (const c of ALL) {
    assert.ok(DISPLAY_PAGES.includes(DISPLAY_FOLLOW[c]), c);
    assert.ok(PAGE_TABS.live.includes(LIVE_FOLLOW[c]), c);
  }
  assert.equal(DISPLAY_FOLLOW.foot, 'cockpit');
  assert.equal(LIVE_FOLLOW.quantum, 'now');
});

test('a new context switches at once when the page was not touched', () => {
  assert.deepEqual(followStep(base), { kind: 'go', to: 'ship' });
  assert.deepEqual(followStep({ ...base, handled: null }), { kind: 'go', to: 'ship' });
});

test('never mid-interaction: a touch less than 10 s ago waits for the rest', () => {
  assert.deepEqual(followStep({ ...base, touchedAt: base.now - 4_000 }), { kind: 'wait', ms: 6_000 });
  assert.deepEqual(followStep({ ...base, touchedAt: base.now - FOLLOW_IDLE_MS }), { kind: 'go', to: 'ship' });
  assert.deepEqual(followStep({ ...base, touchedAt: base.now - 500, idleMs: 1_000 }), { kind: 'wait', ms: 500 });
});

test('a handled context (acted on, or picked over by hand) does nothing until it changes', () => {
  assert.deepEqual(followStep({ ...base, handled: 'ship' }), { kind: 'none' });
  assert.deepEqual(followStep({ ...base, handled: 'ship', context: 'quantum' }), { kind: 'go', to: 'quantum' });
});

test('no context, the switch off or the page hidden: stay', () => {
  assert.deepEqual(followStep({ ...base, context: null }), { kind: 'none' });
  assert.deepEqual(followStep({ ...base, on: false }), { kind: 'none' });
});

test('a page just opened takes its first context as it is, on or off', () => {
  assert.deepEqual(followStep({ ...base, handled: undefined }), { kind: 'adopt', context: 'ship' });
  assert.deepEqual(followStep({ ...base, on: false, handled: undefined }), { kind: 'adopt', context: 'ship' });
  assert.deepEqual(followStep({ ...base, handled: undefined, context: null }), { kind: 'none' });
});

test('turned on: at once in the window where it was pressed, after the idle wait in the other', () => {
  const touched = { handled: 'ship' as FollowPage, touchedAt: base.now - 2_000 };
  const here = followTurnedOn(touched, true);
  assert.deepEqual(here, { handled: null, touchedAt: null });
  assert.deepEqual(followStep({ ...base, ...here, context: 'ship' }), { kind: 'go', to: 'ship' });
  // The other window heard of it through the storage event: a pick or scroll 2 s ago still holds.
  const other = followTurnedOn(touched, false);
  assert.deepEqual(other, { handled: null, touchedAt: base.now - 2_000 });
  assert.deepEqual(followStep({ ...base, ...other, context: 'ship' }), { kind: 'wait', ms: FOLLOW_IDLE_MS - 2_000 });
  // Left alone there, it follows once the wait is over.
  assert.deepEqual(followStep({ ...base, ...other, context: 'ship', now: base.now + FOLLOW_IDLE_MS }), { kind: 'go', to: 'ship' });
});

test('shown again in the same mount (Live after Missions & stats): stays where you left it', () => {
  // On Missions & stats the page is hidden: a context change there does nothing...
  let m = { handled: 'foot' as FollowPage | null | undefined, touchedAt: base.now - 60_000 };
  assert.deepEqual(followStep({ ...base, ...m, on: false, context: 'ship' }), { kind: 'none' });
  // ...and back on Live it is taken as it is, not acted on 10 s later.
  m = followShown(m);
  assert.equal(m.handled, undefined);
  assert.equal(m.touchedAt, base.now - 60_000);
  const step = followStep({ ...base, ...m, context: 'ship' });
  assert.deepEqual(step, { kind: 'adopt', context: 'ship' });
  // The next change is followed as usual.
  assert.deepEqual(followStep({ ...base, handled: 'ship', touchedAt: m.touchedAt, context: 'quantum' }), { kind: 'go', to: 'quantum' });
});

test('the runes side: only this window\'s press resets the touch, and a page shown again counts as opened', () => {
  const store = readFileSync(new URL('../src/lib/stores/follow.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /if \(on && !this\.on\) this\.turnedOnHere\+\+;/, 'set() marks a press in this window');
  // The storage listener sets `on` only, never the press mark.
  const listener = store.slice(store.indexOf("addEventListener('storage'"), store.indexOf('set(on: boolean)'));
  assert.ok(!listener.includes('turnedOnHere'), 'the other window\'s change is not a press here');
  assert.match(store, /followTurnedOn\(\{ handled, touchedAt \}, here !== seenHere\)/);
  assert.match(store, /followLook\(\{ handled, touchedAt \}, \{ active, wasActive, switchOn: followSetting\.on, context, now: Date\.now\(\) \}\)/);
  assert.match(store, /\(\{ handled, touchedAt \} = look\.marks\);/);
});

test('the mock walks every context, 15 s each, longer than the 10 s wait', () => {
  assert.ok(CONTEXT_WALK_S * 1000 > FOLLOW_IDLE_MS);
  assert.deepEqual([...CONTEXT_WALK].sort(), [...ALL].sort());
  assert.deepEqual(contextStepAt('walk', 0), { step: 'foot', from: 0 });
  assert.deepEqual(contextStepAt('walk', 16), { step: 'ship', from: 15 });
  assert.deepEqual(contextStepAt('walk', CONTEXT_WALK_S * CONTEXT_WALK.length + 1), { step: 'foot', from: CONTEXT_WALK_S * CONTEXT_WALK.length });
  assert.deepEqual(contextStepAt('mining', 999), { step: 'mining', from: 0 });
  assert.ok(CONTEXT_DEMO_STATES.includes('walk'));
});

test('each mock context reads back as its own follow page', () => {
  const st = { lights: true, gear: false, shields: true };
  for (const [i, step] of CONTEXT_WALK.entries()) {
    // t = 55 s is the plain cycle's aligning: the demo holds the drive idle but for `quantum`.
    const f = mockFrame(template, i, 55, st, 1);
    const ctx = applyContextDemo(f, step, 42);
    assert.equal(ctx.since, 42);
    assert.equal(followPage(ctx, f.snapshot), step, step);
  }
  const foot = mockFrame(template, 9, 10, st, 1);
  applyContextDemo(foot, 'foot', null);
  assert.equal(foot.snapshot.ship, null, 'on foot there is no vehicle');
});
