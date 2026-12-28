// Live telemetry alerts (experimental): the webview's audio queue, recent list and threshold
// text (src/lib/telemetryAlerts.ts), and the TS mock's alerts against the Rust mock's samples.
// Synthetic data only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { AlertAudioQueue, AlertPlayer, MISSILE_STALE_CAP_MS, NOTIFICATION_MODES, STALE_CAP_MS, fromShown, silencedBy, heldRules, isChanged, mergeRecent, thresholdText, tonePattern, toShown, withOverride } from '../src/lib/telemetryAlerts.ts';
import { createTelemetryMock, mockAlertEngine, renderAlert, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import { migratedSounds } from '../src/lib/soundPlan.ts';
import type { TelemetryAlert, TelemetryAlerts, TelemetryEvent } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const view = samples.telemetry_alerts as TelemetryAlerts;
const rule = (id: string) => view.rules.find((r) => r.id === id)!;

const alert = (rule: string, severity: TelemetryAlert['severity'], sound: string | null = severity): TelemetryAlert => ({ rule, severity, text: rule, speech: null, sound, value: null, at_ms: 0, test: false, plan: null, pc_sound: true, sound_only: false });

test('the Rust samples: off by default, every rule but corpse, heart rate and minor injury on, alerts on the frame event', () => {
  assert.equal(view.settings.notifications, 'off');
  assert.deepEqual(view.settings.sounds, migratedSounds(false), 'each severity its own tone, nothing else');
  assert.deepEqual(view.settings.overrides, {});
  // Every rule on except corpse (spec C4), heart rate and minor injury, which ship off; none changed from its default.
  assert.ok(view.rules.length >= 15 && view.rules.every((r) => r.enabled === !['corpse', 'heart_rate_high', 'injury_minor'].includes(r.id) && !isChanged(r)));
  const ev = samples.telemetry_event_alert as TelemetryEvent;
  assert.equal(ev.alerts.length, 1);
  assert.equal(ev.alerts[0]!.rule, 'hull_half');
  assert.equal((samples.telemetry_event_frame as TelemetryEvent).alerts.length, 0);
  const on = samples.telemetry_alerts_configure as TelemetryAlerts;
  assert.equal(on.settings.notifications, 'in_app_sound');
  const hull = on.rules.find((r) => r.id === 'hull_half')!;
  assert.equal(hull.threshold, 0.6);
  assert.ok(Math.abs(hull.rearm! - 0.7) < 1e-9, 'the re-arm gap moves with the threshold');
  assert.ok(isChanged(hull));
});

test('one alert at a time, critical first and cutting in', () => {
  const q = new AlertAudioQueue(2000, 6, 10_000);
  q.submit(alert('a', 'warn'), 0);
  q.submit(alert('b', 'info'), 0);
  q.submit(alert('silent', 'warn', null), 0);
  assert.equal(q.size, 2, 'an alert without sound or speech is not queued');
  assert.equal(q.next(0)?.alert.rule, 'a', 'warn before info');
  assert.equal(q.next(200), null, 'one at a time');
  q.submit(alert('c', 'critical'), 300);
  const c = q.next(300);
  assert.equal(c?.alert.rule, 'c');
  assert.equal(c?.preempt, true, 'critical cuts off a warn still playing');
  assert.equal(q.next(1500), null, 'the gap after a start');
  assert.equal(q.next(2700)?.alert.rule, 'b');
  // A newer alert of the same rule replaces the waiting one; old ones expire.
  q.submit(alert('d', 'warn'), 3000);
  q.submit(alert('d', 'warn'), 3100);
  assert.equal(q.size, 1);
  assert.equal(q.next(20_000), null, 'expired after 10 s');
  // At most `max` wait: the least important, oldest goes first.
  const small = new AlertAudioQueue(2000, 2, 10_000);
  small.submit(alert('x', 'info'), 0);
  small.submit(alert('y', 'warn'), 1);
  small.submit(alert('z', 'warn'), 2);
  assert.equal(small.size, 2);
  assert.equal(small.next(3)?.alert.rule, 'y');
  assert.ok(small.wakeAt(3)! >= 2003);
});

test('timer alerts ignore the Notifications choice: only Mute clears them', () => {
  const sounds = { muted: false };
  assert.equal(silencedBy({ notifications: 'in_app_sound', sounds }), null);
  assert.equal(silencedBy({ notifications: 'in_app', sounds }), 'rules');
  assert.equal(silencedBy({ notifications: 'off', sounds }), 'rules');
  assert.equal(silencedBy({ notifications: 'off', sounds: { muted: true } }), 'all');
  assert.equal(silencedBy({ notifications: 'in_app_sound', sounds: { muted: true } }), 'all');

  const q = new AlertAudioQueue(2000, 6, 10_000);
  q.submit(alert('hangar_open', 'warn'), 0, true);
  q.submit(alert('hull_half', 'warn'), 0);
  // The timer's plays now: dropping the rules keeps it sounding and waiting ones of the timers.
  assert.equal(q.next(0)?.alert.rule, 'hangar_open');
  q.submit(alert('zone_left', 'info'), 0, true);
  assert.equal(q.dropRules(100), false, 'a timer alert plays on');
  assert.equal(q.size, 1);
  assert.equal(q.next(5000)?.alert.rule, 'zone_left');
  // A rule's alert that plays is stopped.
  q.submit(alert('hull_low', 'critical'), 6000);
  assert.equal(q.next(9000)?.alert.rule, 'hull_low');
  assert.equal(q.dropRules(9100), true);
  assert.equal(q.size, 0);
});

test('missile stages: each once in order, a higher stage cuts in and drops a waiting lower one', () => {
  // 1 -> 2 -> 3 while each is still sounding: stage 2 (warn) cuts off stage 1 (warn), stage 3 cuts off stage 2.
  const q2 = new AlertAudioQueue(2000, 6, 10_000);
  q2.submit(alert('missile_lock', 'warn'), 0);
  assert.equal(q2.next(0)?.alert.rule, 'missile_lock');
  q2.submit(alert('missile_locked', 'warn'), 300);
  const s2 = q2.next(300);
  assert.equal(s2?.alert.rule, 'missile_locked');
  assert.equal(s2?.preempt, true, 'a higher stage cuts in at the same severity');
  q2.submit(alert('missile_incoming', 'critical'), 600);
  const s3 = q2.next(600);
  assert.equal(s3?.alert.rule, 'missile_incoming');
  assert.equal(s3?.preempt, true);
  assert.equal(q2.size, 0);
  // A lower stage waiting behind something else is dropped when a higher one arrives: stage 3
  // plays first and stage 2 never plays after it.
  const q3 = new AlertAudioQueue(2000, 6, 10_000);
  q3.submit(alert('hull_critical', 'critical'), 0);
  q3.next(0);
  q3.submit(alert('missile_locked', 'warn'), 100);
  q3.submit(alert('missile_incoming', 'critical'), 200);
  assert.equal(q3.size, 1);
  assert.equal(q3.next(3000)?.alert.rule, 'missile_incoming');
  assert.equal(q3.next(9000), null);
  // A lower stage never cuts in over a higher one.
  const q4 = new AlertAudioQueue(2000, 6, 10_000);
  q4.submit(alert('missile_locked', 'warn'), 0);
  q4.next(0);
  q4.submit(alert('missile_lock', 'warn'), 100);
  assert.equal(q4.next(100), null);
});

test('a higher missile stage cuts in ahead of an older alert of its severity that waits', () => {
  const q = new AlertAudioQueue(2000, 6, 10_000);
  q.submit(alert('missile_lock', 'warn'), 0);
  assert.equal(q.next(0)?.alert.rule, 'missile_lock');
  q.submit(alert('hit_warning', 'warn'), 100);
  q.submit(alert('missile_locked', 'warn'), 300);
  const s2 = q.next(300);
  assert.equal(s2?.alert.rule, 'missile_locked');
  assert.equal(s2?.preempt, true);
  // A more severe alert still goes first.
  const q2 = new AlertAudioQueue(2000, 6, 10_000);
  q2.submit(alert('missile_lock', 'warn'), 0);
  q2.next(0);
  q2.submit(alert('hull_critical', 'critical'), 100);
  q2.submit(alert('missile_locked', 'warn'), 200);
  assert.equal(q2.next(200)?.alert.rule, 'hull_critical');
});

test('missile inbound cuts off a critical line that plays and jumps the queue; other criticals still wait', () => {
  const q = new AlertAudioQueue(2000, 6, 10_000);
  q.submit(alert('hull_critical', 'critical'), 0);
  assert.equal(q.next(0)?.alert.rule, 'hull_critical');
  q.submit(alert('oxygen_low', 'critical'), 100);
  assert.equal(q.next(100), null, 'a critical waits behind a critical that plays');
  q.submit(alert('missile_incoming', 'critical'), 200);
  const m = q.next(200);
  assert.equal(m?.alert.rule, 'missile_incoming', 'ahead of the older critical that waits');
  assert.equal(m?.preempt, true, 'cuts off the line playing');
  assert.equal(q.next(300), null, 'the other critical still waits');
  assert.equal(q.next(9000)?.alert.rule, 'oxygen_low');
  // Right after a start (the gap) it still starts at once.
  const g = new AlertAudioQueue(2000, 6, 10_000);
  g.submit(alert('hull_critical', 'critical'), 0);
  g.played(g.next(0)!.alert, 0, 100);
  g.submit(alert('missile_incoming', 'critical'), 500);
  assert.equal(g.next(500)?.alert.rule, 'missile_incoming', 'no gap');
});

test('the player (the LAN view page): one alert at a time, a critical cuts in and stops the one playing', async () => {
  let now = 0;
  const played: string[] = [];
  let stops = 0;
  const p = new AlertPlayer({
    steps: (a) => [{ kind: 'tone', tone: a.severity, gain: 0.5 }],
    play: async (steps) => {
      played.push(steps.length ? String(now) : '');
      return { ms: 1500, voiceEndMs: null };
    },
    stopAll: () => stops++,
    now: () => now,
  });
  p.submit([alert('a', 'warn'), alert('b', 'warn')]);
  assert.equal(played.length, 1, 'one at a time');
  now = 100;
  p.submit([alert('c', 'critical')]);
  assert.equal(played.length, 2, 'the critical one cut in');
  assert.equal(stops, 1, 'after stopping the one playing');
  await new Promise((r) => setTimeout(r, 0));
  p.stop();
  assert.equal(p.queue.next(10_000), null, 'stop forgets what waits');
});

test("an own file's real length holds the next alert back", () => {
  const file = (rule: string): TelemetryAlert => ({ ...alert(rule, 'warn', null), plan: { tone: null, speech: null, file: '0123456789abcdef', fallback_tone: 'warn', voice: null } });
  const q = new AlertAudioQueue(2000, 6, 60_000);
  q.submit(file('a'), 0);
  const a = q.next(0)!;
  assert.equal(a.alert.rule, 'a');
  // Decoded: 8 s, not the 3 s guessed.
  q.played(a.alert, 0, 8000);
  q.submit(alert('b', 'warn'), 100);
  assert.equal(q.next(5000), null, 'still playing at 5 s');
  assert.ok(q.wakeAt(5000)! >= 8000);
  assert.equal(q.next(8000)?.alert.rule, 'b');
  // A late answer for an alert no longer playing changes nothing.
  q.played(a.alert, 0, 60_000);
  q.submit(alert('c', 'warn'), 8100);
  assert.equal(q.next(10_700)?.alert.rule, 'c');
});

test('a stand-in tone for words nothing could speak holds the next alert back for the tone only', async () => {
  const words = 'Hydrogen is low, find a station and refuel before the tank runs dry out here';
  const spoken = (rule: string): TelemetryAlert => ({ ...alert(rule, 'warn', null), speech: words, plan: { tone: null, speech: words, file: null, fallback_tone: 'warn', voice: null } });
  for (const toneInstead of [false, true]) {
    const q = new AlertAudioQueue(2000, 6, 60_000);
    q.submit(spoken('a'), 0);
    const a = q.next(0)!;
    q.played(a.alert, 0, toneInstead ? 400 : 0, null, toneInstead);
    q.submit(alert('b', 'warn'), 100);
    // The callout's guess (75 ms a character) is about 6 s; the stand-in tone is 0.4 s.
    assert.equal(q.next(2000)?.alert.rule ?? null, toneInstead ? 'b' : null, `toneInstead ${toneInstead}`);
  }
  // The LAN view page's player passes it on.
  let now = 0;
  const p = new AlertPlayer({ steps: () => [{ kind: 'speech', text: words, volume: 1, fallback: 'warn', fallbackGain: 0.18 }], play: async () => ({ ms: 400, voiceEndMs: null, toneInstead: true }), stopAll: () => {}, now: () => now });
  p.submit([spoken('a'), alert('b', 'warn')]);
  await new Promise((r) => setTimeout(r, 0));
  assert.ok(p.queue.wakeAt(0)! <= 2000, 'no wait for words that were never spoken');
  p.stop();
});

test('a late pump (a hidden window throttles timers to 1 s, then about a minute) does not drop a waiting alert, within a cap', () => {
  const q = new AlertAudioQueue(2000, 6, 10_000);
  q.submit(alert('a', 'warn'), 0);
  const a = q.next(0)!;
  assert.equal(a.alert.rule, 'a');
  q.played(a.alert, 0, 0);
  q.submit(alert('b', 'warn'), 100);
  // The pump asks to run at the end of the gap; the hidden window's timer fires a minute later.
  const due = q.wakeAt(100)!;
  assert.equal(due, 2000);
  assert.equal(q.next(25_000)?.alert.rule, 'b', 'still there 25 s later: the wait was the timer, not the alert');
  // But never minutes late (a PC asleep, a phone locked): older than ttl + STALE_CAP_MS is dropped.
  const late = new AlertAudioQueue(2000, 6, 10_000);
  late.submit(alert('a', 'warn'), 0);
  late.played(late.next(0)!.alert, 0, 0);
  late.submit(alert('b', 'warn'), 100);
  late.wakeAt(100);
  assert.equal(late.next(10_000 + STALE_CAP_MS + 101), null, 'past the cap: dropped whatever the credit');
  // The missile stages get a tighter cap: a stale callout is worse than silence.
  const m = new AlertAudioQueue(2000, 6, 10_000);
  m.submit(alert('hull', 'warn'), 0);
  m.played(m.next(0)!.alert, 0, 0);
  m.submit(alert('missile_locked', 'warn'), 100);
  m.submit(alert('fuel', 'warn'), 100);
  m.wakeAt(100);
  const n = m.next(10_000 + MISSILE_STALE_CAP_MS + 1000);
  assert.equal(n?.alert.rule, 'fuel', 'the missile stage is gone, the other alert plays');
  assert.equal(m.size, 0);
  // A test alert never expires.
  const t = new AlertAudioQueue(2000, 6, 10_000);
  t.submit({ ...alert('x', 'warn'), test: true }, 0);
  assert.equal(t.next(600_000)?.alert.rule, 'x');
  // Only the time the pump could have run counts: waiting past the TTL while pumps came on time drops it.
  const q2 = new AlertAudioQueue(2000, 6, 10_000);
  q2.submit(alert('hull', 'critical'), 0);
  q2.played(q2.next(0)!.alert, 0, 30_000);
  q2.submit(alert('fuel', 'warn'), 100);
  assert.equal(q2.wakeAt(100), 30_000, 'waits behind a long file');
  assert.equal(q2.next(30_000), null, 'waited 29.9 s with the pump on time: expired');
  // A pump that runs early (a submit) counts no lateness.
  const q3 = new AlertAudioQueue(2000, 6, 10_000);
  q3.submit(alert('x', 'warn'), 0);
  q3.played(q3.next(0)!.alert, 0, 0);
  q3.submit(alert('y', 'info'), 500);
  q3.wakeAt(500);
  q3.submit(alert('z', 'info'), 1000);
  assert.equal(q3.next(1000), null, 'still in the gap');
  assert.equal(q3.next(11_500), null, 'no timer was asked for since: y and z expired');
});

test('the queue holds the next alert back by how late the last one sounded (waitMs)', () => {
  const q = new AlertAudioQueue(2000, 6, 60_000);
  q.submit(alert('a', 'warn'), 0);
  const a = q.next(0)!;
  // A voice line waited for 3 s in vain: the words came 3 s later than the tone's end.
  q.played(a.alert, 0, 600, null, false, 3000);
  q.submit(alert('b', 'warn'), 100);
  assert.equal(q.next(3000), null, 'not over the late words');
  assert.ok(q.wakeAt(3000)! >= 3600);
});

test('the player pumps on wake (focus, visibility): what a throttled timer held back plays now', async () => {
  let now = 0;
  const played: string[] = [];
  const p = new AlertPlayer({
    steps: () => [{ kind: 'tone', tone: 'warn', gain: 0.5 }],
    play: async () => ({ ms: 300, voiceEndMs: null }),
    stopAll: () => {},
    now: () => now,
  });
  const orig = p.queue.next.bind(p.queue);
  p.queue.next = (t: number) => {
    const n = orig(t);
    if (n) played.push(n.alert.rule);
    return n;
  };
  p.submit([alert('a', 'warn'), alert('b', 'warn')]);
  assert.deepEqual(played, ['a']);
  await new Promise((r) => setTimeout(r, 0));
  // The page was hidden; its timer has not fired 25 s later. Focus comes back.
  now = 25_000;
  p.wake();
  assert.deepEqual(played, ['a', 'b'], 'b plays on wake, not dropped as 25 s old');
  p.stop();
});

test('tones, the recent list and thresholds as typed', () => {
  assert.equal(tonePattern(null, 'critical'), null);
  assert.equal(tonePattern('critical', 'critical')?.beeps, 3);
  assert.equal(tonePattern('custom', 'warn')?.beeps, 2, 'an unknown id falls back to its severity');
  const list = Array.from({ length: 50 }, (_, i) => alert(`r${i}`, 'info'));
  const merged = mergeRecent(list, [alert('new1', 'warn'), alert('new2', 'warn')], 50);
  assert.equal(merged.length, 50);
  assert.deepEqual(
    merged.slice(0, 2).map((a) => a.rule),
    ['new2', 'new1'],
  );
  assert.equal(mergeRecent(list, [], 50), list, 'no alert, same list (no re-render)');
  const boost = rule('boost_low');
  assert.equal(toShown(boost, 0.25), 25);
  assert.equal(fromShown(boost, 30), 0.3);
  assert.equal(thresholdText(boost), '≤ 25% (arms again above 35%)');
  assert.equal(thresholdText(rule('g_load')), null, 'a composite has no threshold');
  assert.equal(toShown(rule('health_low'), 30), 30);
});

test('an override back at its default drops out', () => {
  const s = view.settings;
  const boost = rule('boost_low');
  const off = withOverride(s, boost, { enabled: false });
  assert.deepEqual(off.overrides.boost_low, { enabled: false, cooldown_s: null, value: null, rearm: null });
  assert.deepEqual(withOverride(off, boost, { enabled: true }).overrides, {});
  const moved = withOverride(s, boost, { value: 0.3, rearm: null });
  assert.equal(moved.overrides.boost_low?.value, 0.3);
  assert.deepEqual(withOverride(moved, boost, { value: 0.25 }).overrides, {});
  assert.deepEqual(withOverride(moved, boost, null).overrides, {});
});

test('templates render like the Rust engine', () => {
  assert.equal(renderAlert('Boost {pct}%', 0.234), 'Boost 23%');
  assert.equal(renderAlert('Health {value:.0f}', 29.6), 'Health 30');
  assert.equal(renderAlert('Hull {pct}%', null), 'Hull ?%');
});

test('the mock engine: a baseline first, one alert per crossing, cooldown', () => {
  const e = mockAlertEngine();
  const rules = view.rules.filter((r) => r.id === 'boost_low');
  const raw = (b: number) => ({ vehicle: { state: { name: 'X', flight: { instruments: { boost: { reserves: b } } } } } });
  const fired: number[] = [];
  const run = (from: number, n: number, b: number) => {
    for (let i = 0; i < n; i++) {
      const t = from + i * 0.1;
      if (e.evaluate(rules, raw(b), t, 0).length) fired.push(Math.round(t * 10) / 10);
    }
  };
  run(0, 20, 0.1); // low from the start: baseline
  run(2, 5, 0.5); // past the re-arm point
  run(2.5, 5, 0.2); // fires
  run(3, 5, 0.5);
  run(3.5, 5, 0.2); // within the 15 s cooldown
  assert.deepEqual(fired, [2.5]);
});

function mock() {
  const ticks: (() => void)[] = [];
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame, recordings: samples.telemetry_recordings, alerts: view };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw Object.assign(new Error(msg), { code: c });
    },
    log: () => {},
    every: (_ms, f) => {
      ticks.push(f);
      return () => ticks.splice(ticks.indexOf(f), 1);
    },
  });
  const events: TelemetryEvent[] = [];
  m.onTelemetry((e) => events.push(e));
  return { h: m.handlers, events, tick: (n: number) => Array.from({ length: n }, () => [...ticks].forEach((t) => t())) };
}

const ptu = { install: 'inst-7f3a', channel: 'PTU' };

test('the TS mock: notifications are their own choice, and a test alert matches the Rust one', async () => {
  const { h, events, tick } = mock();
  await h.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 2942, triggers: true }, replace_other: false } });
  assert.equal((await h.telemetry_alerts({})).settings.notifications, 'off', 'Metrics + actions leave notifications off');
  await assert.rejects(async () => h.telemetry_alert_test({ req: { rule: 'hull_half' } }), (e: { code: string }) => e.code === 'invalid');
  await h.telemetry_start({ req: ptu });
  tick(5);
  assert.ok(events.every((e) => e.alerts.length === 0));
  const rust = samples.telemetry_alerts_configure as TelemetryAlerts;
  // The Rust sample's critical sound is its mock's first import: the TS mock's is the same bytes.
  await assert.rejects(async () => h.telemetry_alerts_configure({ req: rust.settings }), (e: { code: string }) => e.code === 'invalid', 'a sound not in the library');
  const lib = await h.telemetry_sound_import({});
  assert.deepEqual(lib.files, (samples.telemetry_sound_import as { files: unknown[] }).files);
  const v = await h.telemetry_alerts_configure({ req: rust.settings });
  assert.deepEqual(
    v.rules.map((r) => [r.id, r.enabled, r.cooldown_s, r.threshold]),
    rust.rules.map((r) => [r.id, r.enabled, r.cooldown_s, r.threshold]),
  );
  assert.equal(v.evaluating, true);
  // The quick Mute: that switch only, as the Rust sample.
  const muted = await h.telemetry_alerts_mute({ req: { muted: true } });
  assert.deepEqual(muted.settings, (samples.telemetry_alerts_mute as TelemetryAlerts).settings);
  assert.deepEqual({ ...muted.settings, sounds: { ...muted.settings.sounds, muted: false } }, v.settings);
  await h.telemetry_alerts_mute({ req: { muted: false } });
  // A panel's sound mode, as the Rust side: On and Critical only choose In app + sound, Off is Mute.
  await h.telemetry_alerts_configure({ req: { ...v.settings, notifications: 'off' } });
  assert.equal((await h.telemetry_alerts_mute({ req: { muted: true } })).settings.notifications, 'off');
  const only = (await h.telemetry_alerts_mute({ req: { muted: false, critical_only: true } })).settings;
  assert.deepEqual([only.notifications, only.sounds.muted, only.sounds.critical_only], ['in_app_sound', false, true]);
  await h.telemetry_alerts_configure({ req: v.settings });
  const t = await h.telemetry_alert_test({ req: { rule: 'hull_half' } });
  const r = samples.telemetry_alert_test as TelemetryAlert;
  assert.deepEqual({ ...t, at_ms: 0, speech: null, plan: t.plan && { ...t.plan, speech: null } }, { ...r, at_ms: 0, speech: null, plan: r.plan && { ...r.plan, speech: null } }, 'the TS rules carry no callout text');
  const te = await h.telemetry_alert_test({ req: { rule: 'event:qt_route' } });
  const re = samples.telemetry_alert_test_event as TelemetryAlert;
  assert.deepEqual({ ...te, at_ms: 0 }, { ...re, at_ms: 0 });
  assert.equal(te.sound_only, true);
  await assert.rejects(async () => h.telemetry_alerts_configure({ req: { ...rust.settings, overrides: { g_load: { enabled: null, cooldown_s: null, value: 3, rearm: null } } } }), (e: { code: string }) => e.code === 'invalid');
  await h.telemetry_stop({});
});

test('holding now: the active rules by severity with their short description; unknown ids left out', () => {
  const view = samples.telemetry_alerts as TelemetryAlerts;
  const rules = view.rules;
  const crit = rules.find((r) => r.severity === 'critical')!;
  const warn = rules.find((r) => r.severity === 'warn' && r.description.includes(' ('))!;
  const held = heldRules({ rules, active: [warn.id, 'no_such_rule', crit.id] });
  assert.deepEqual(held.map((h) => h.id), [crit.id, warn.id]);
  assert.equal(held[1]!.text, warn.description.split(' (')[0]);
  assert.equal(held[1]!.description, warn.description);
  assert.deepEqual(heldRules(null), []);
  assert.deepEqual(heldRules({ rules, active: [] }), []);
});

test('the mock alert engine reports what holds now, fired or not', () => {
  const e = mockAlertEngine();
  const rule = { id: 'r', enabled: true, kind: 'threshold', path: 'x', op: '>=', threshold: 1, rearm: 0.5, cooldown_s: 0, message: 'm', severity: 'warn', sound: null } as never;
  e.evaluate([rule], { x: 2 }, 0, 0);
  assert.deepEqual(e.held(), ['r'], 'held while settling, though nothing fires');
  e.evaluate([rule], { x: 0 }, 5, 5);
  assert.deepEqual(e.held(), []);
});

test('notification modes: Off, In app, In app + sound (Settings and the Live page share them)', () => {
  assert.deepEqual(
    NOTIFICATION_MODES.map((m) => m.id),
    ['off', 'in_app', 'in_app_sound'],
  );
  for (const m of NOTIFICATION_MODES) assert.ok(m.label && m.hint, m.id);
});

test('finding an alert: by words of its id, what it says or its severity', async () => {
  const { ruleMatches, ruleTitle } = await import('../src/lib/telemetryAlerts.ts');
  const r = { id: 'fuel.hydrogen_low', description: 'Hydrogen fuel under the threshold', severity: 'warn' } as const;
  for (const q of ['', '  ', 'fuel', 'hydrogen low', 'LOW hydro', 'warning', 'threshold fuel', 'fuel.hydrogen_low']) assert.ok(ruleMatches(r, q), q);
  assert.equal(ruleTitle('shield_face_down'), 'Shield face down');
  for (const q of ['shield', 'fuel shield']) assert.ok(!ruleMatches(r, q), q);
});
