// Alert sounds on a paired device (src/lib/remote/sound.ts, transport.ts `sound`): the device's
// own preferences, own files by library id only, and no old or repeated alert after a sleep, a
// reconnect or in a second tab. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ALERT_OLD_MS, AlertGate, MISSILE_OLD_MS, PLAYED_KEY, SEEN_MAX, SOUND_FETCH_MS, SOUND_KEY, SOUND_OFF, clockAhead, forgetSound, isSoundId, loadSound, parseSound, saveSound } from '../src/lib/remote/sound.ts';
import { createRemoteTransport } from '../src/lib/remote/transport.ts';
import { playbackSteps } from '../src/lib/soundPlan.ts';
import { shape } from '../src/lib/contract/mock-telemetry.ts';
import type { TelemetryAlert, TelemetryAlerts } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const alert = (rule: string, severity: TelemetryAlert['severity'] = 'warn'): TelemetryAlert => ({ rule, severity, text: rule, speech: null, sound: severity, value: null, at_ms: 0, test: false, plan: null, pc_sound: false, sound_only: false });

function store() {
  const m = new Map<string, string>();
  return { m, getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
}

test('preferences: off until turned on, kept on this device, checked, gone with the pairing', () => {
  const s = store();
  assert.deepEqual(loadSound(s), SOUND_OFF);
  assert.deepEqual(loadSound(null), SOUND_OFF);
  const mine = { on: true, volume: 40, tone_volume: 70, speech_volume: 0, muted: false, critical_only: true };
  saveSound(s, mine);
  assert.deepEqual(loadSound(s), mine);
  assert.deepEqual(parseSound('not json'), SOUND_OFF);
  assert.deepEqual(parseSound('null'), SOUND_OFF);
  assert.deepEqual(parseSound('{"on":"yes","volume":900,"tone_volume":-3,"speech_volume":"x","muted":1}'), { ...SOUND_OFF, volume: 100, tone_volume: 0 });
  s.setItem(PLAYED_KEY, '["1:a"]');
  forgetSound(s);
  assert.equal(s.m.size, 0);
  // A browser that keeps nothing.
  const bad = { getItem: () => assert.fail(), setItem: () => { throw new Error('full'); }, removeItem: () => { throw new Error('no'); } };
  saveSound(bad, mine);
  forgetSound(bad);
  assert.equal(SOUND_KEY.startsWith('codex-lan-'), true);
});

test("the device's volume, Mute and Critical only decide, not the PC's", () => {
  const plan = { tone: null, speech: null, file: '0123456789abcdef', fallback_tone: 'warn', voice: null };
  const on = { ...SOUND_OFF, on: true, volume: 50 };
  const step = playbackSteps(plan, 'warn', on).steps[0]!;
  assert.deepEqual([step.kind, step.kind === 'file' && step.file, step.kind === 'file' && step.fallback], ['file', '0123456789abcdef', 'warn']);
  assert.equal(playbackSteps(plan, 'warn', { ...on, muted: true }).silence, 'muted');
  assert.equal(playbackSteps(plan, 'warn', { ...on, critical_only: true }).silence, 'critical-only');
  assert.equal(playbackSteps(plan, 'critical', { ...on, critical_only: true }).steps.length, 1);
});

test('clocks: the difference comes from a quick answer only', () => {
  assert.equal(clockAhead(10_050, 1000, 1100), 9000);
  assert.equal(clockAhead(900, 1000, 1100), -150);
  assert.equal(clockAhead(10_050, 1000, 9000), null, 'a slow answer tells nothing');
  assert.equal(clockAhead(10_050, 1000, 900), null);
  assert.equal(clockAhead(undefined, 1000, 1100), null);
});

test('an alert that comes late is no news; the PC clock may be anything', () => {
  const g = new AlertGate(null);
  // The PC is an hour ahead of this device.
  g.ahead = 3_600_000;
  const sent = 1_000_000 + g.ahead;
  assert.equal(g.take([alert('fuel')], sent, 1_000_000 + ALERT_OLD_MS).length, 1);
  assert.equal(g.take([alert('hull')], sent, 1_000_001 + ALERT_OLD_MS).length, 0);
  assert.equal(g.take([alert('missile_locked', 'critical')], sent, 1_000_001 + MISSILE_OLD_MS).length, 0, 'a missile goes sooner');
  // Not known yet: an alert is shown rather than lost.
  g.ahead = null;
  assert.equal(g.take([alert('oxygen')], sent, 9_999_999_999).length, 1);
});

test('the same alert is taken once, and played once over two tabs and a reload', () => {
  const s = store();
  const [a, b] = [new AlertGate(s), new AlertGate(s)];
  const list = [alert('fuel'), alert('hull')];
  assert.equal(a.take(list, 5000, 5000).length, 2);
  assert.equal(a.take(list, 5000, 5100).length, 0, 'again after a reconnect');
  assert.equal(a.take([alert('fuel')], 9000, 9000).length, 1, 'the rule fired again');
  assert.equal(b.take(list, 5000, 5000).length, 2, 'the other tab shows it too');
  assert.equal(a.claim(list, 5000).length, 2);
  assert.equal(b.claim(list, 5000).length, 0, 'but plays nothing');
  assert.equal(new AlertGate(s).claim(list, 5000).length, 0, 'nor after a reload');
  for (let i = 0; i < 100; i++) a.claim([alert('x')], 10_000 + i);
  assert.equal(JSON.parse(s.getItem(PLAYED_KEY)!).length, SEEN_MAX, 'a short list');
  // A PC that says no time, and storage that is broken: it plays.
  assert.equal(a.claim(list, null).length, 2);
  s.setItem(PLAYED_KEY, '{');
  assert.equal(a.claim(list, 5000).length, 2);
});

test('a muted tab leaves the alert to the tab that is not', () => {
  const s = store();
  const [muted, loud] = [new AlertGate(s), new AlertGate(s)];
  const list = [alert('fuel'), alert('missile_locked', 'critical')];
  assert.deepEqual(muted.claim(list, 7000, () => false), []);
  // Critical only takes the critical one, and leaves the other.
  assert.deepEqual(muted.claim(list, 7000, (a) => a.severity === 'critical').map((a) => a.rule), ['missile_locked']);
  assert.deepEqual(loud.claim(list, 7000).map((a) => a.rule), ['fuel']);
  // And the choices are one set per device: the page follows another tab's change.
  const app = readFileSync(new URL('../src/RemoteApp.svelte', import.meta.url), 'utf8');
  assert.match(app, /addEventListener\('storage', onSoundStored\)/);
});

/** A PC that opens a session and answers the sound route with `answer`. */
function soundPc(answer: (init: RequestInit) => Response | Promise<Response>) {
  const asked: { path: string; body: string }[] = [];
  const json = (v: unknown) => new Response(JSON.stringify(v), { status: 200 });
  const fetch = async (url: string, init: RequestInit = {}) => {
    const path = new URL(url).pathname;
    if (path === '/api/session/challenge') return json({ challenge: 'c' });
    if (path === '/api/session') return json({ sid: 'S'.repeat(22), server_nonce: 'server-nonce-0001' });
    asked.push({ path, body: String(init.body) });
    if (path === '/api/me') return json({ name: 'Phone', actions: 'device_off', now_ms: Date.now() + 60_000 });
    return answer(init);
  };
  return { asked, t: createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: { device: '0011223344556677', key: '07'.repeat(32) }, onUnpaired: () => {}, fetch: fetch as unknown as typeof globalThis.fetch }) };
}

test('own sounds: a library id only, in the body, never in the address', async () => {
  const p = soundPc(() => new Response(new Uint8Array([82, 73, 70, 70])));
  assert.equal((await p.t.sound('0123456789abcdef')).byteLength, 4);
  assert.deepEqual(p.asked, [{ path: '/api/c/alert_sound', body: '{"id":"0123456789abcdef"}' }]);
  // A content pack's sound, a path, a name: refused here, nothing is sent.
  for (const id of ['pack:some-pack:hull_half', '../library.json', 'beep.wav', '0123456789ABCDEF', '']) {
    assert.equal(isSoundId(id), false, id);
    await assert.rejects(p.t.sound(id));
  }
  assert.equal(p.asked.length, 1);
  await assert.rejects(p.t.call('alert_sound' as never, {} as never), 'not a view');
});

test('a sound the PC refuses rejects, so the alert plays its tone', async () => {
  for (const [status, code] of [[404, 'not-found'], [429, 'busy'], [503, 'not-found']] as const) {
    const p = soundPc(() => new Response('{}', { status }));
    await assert.rejects(p.t.sound('0123456789abcdef'), (e: { code: string }) => e.code === code);
  }
});

test('a sound that does not come in time rejects, also behind a request that hangs', async (c) => {
  c.mock.timers.enable({ apis: ['setTimeout'] });
  const p = soundPc(() => new Promise<Response>(() => {}));
  // An earlier request the PC never answers: the sound waits its turn behind it.
  void p.t.call('telemetry_status', {} as never).catch(() => {});
  let code = '';
  const got = p.t.sound('0123456789abcdef').catch((e: { code: string }) => void (code = e.code));
  for (let i = 0; i < 20; i++) await Promise.resolve();
  c.mock.timers.tick(SOUND_FETCH_MS - 1);
  for (let i = 0; i < 20; i++) await Promise.resolve();
  assert.equal(code, '');
  c.mock.timers.tick(1);
  await got;
  assert.equal(code, 'network-off');
});

test('`me` carries how far the PC clock is ahead', async () => {
  const p = soundPc(() => new Response('{}'));
  const ahead = (await p.t.actions.me()).ahead_ms!;
  assert.ok(Math.abs(ahead - 60_000) < 2000, String(ahead));
});

test('In app only: the plan is resolved for a device, the PC itself stays silent', () => {
  const view = samples.telemetry_alerts as TelemetryAlerts;
  const with_ = (notifications: 'off' | 'in_app' | 'in_app_sound') => shape(alert('hull_half'), { ...view.settings, notifications });
  assert.deepEqual([with_('off').plan, with_('off').pc_sound], [null, false]);
  const quiet = with_('in_app');
  assert.equal(quiet.plan?.tone, 'warn');
  assert.deepEqual([quiet.pc_sound, quiet.sound, quiet.speech], [false, null, null]);
  assert.deepEqual([with_('in_app_sound').pc_sound, with_('in_app_sound').sound], [true, 'warn']);
  // The app's windows go by it; the paired page never does.
  const store_ = readFileSync(new URL('../src/lib/stores/telemetryAlerts.svelte.ts', import.meta.url), 'utf8');
  assert.match(store_, /if \(play && a\.pc_sound !== false\) this\.queue\.submit/);
  const page = readFileSync(new URL('../src/RemoteApp.svelte', import.meta.url), 'utf8');
  assert.doesNotMatch(page, /[.]pc_sound/);
});

test('the page: removal ends the sounds, forgets the choices and drops what was read', () => {
  const app = readFileSync(new URL('../src/RemoteApp.svelte', import.meta.url), 'utf8');
  const fn = (name: string) => app.slice(app.indexOf(`function ${name}(`), app.indexOf('\n  }\n', app.indexOf(`function ${name}(`)));
  for (const want of [/player\.stop\(\);/, /setFileLoader\(null\);/, /forgetSound\(storage\);/]) assert.match(fn('onRemoved'), want);
  assert.match(fn('unpair'), /forgetSound\(storage\);/);
});
