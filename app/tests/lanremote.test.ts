// LAN view's paired-page transport (src/lib/remote/transport.ts) against a stand-in PC: only
// served views are called, every request is signed with a rising counter, a lost session is
// opened again once, a removed device goes back to pairing, and events are read from the
// stream. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { hex, hmacSha256, utf8 } from '../src/lib/remote/hmac.ts';
import { authorization, sessionKey } from '../src/lib/remote/protocol.ts';
import { REMOTE_SERVED, STATUS_FIRST_MS, createRemoteTransport, parseSse, unpairedTransport } from '../src/lib/remote/transport.ts';
import { BANNERS_MAX, BANNER_MS, FULLSCREEN_EXIT_FAILED, FULLSCREEN_REFUSED, LAN_NOTES, fullscreenButton, fullscreenFailText, NAME_MAX, PairFailure, RECONNECT_MS, STOPPED_ON_DEVICE, cleanDeviceName, lanNoteOf, pairFailText, pairFailureOf, pairRefusal, reconnectDelay, remoteHero, takeBanners, type PairReason } from '../src/lib/remote/view.ts';
import { demoActionsApi, parseReady, pressFeedback, readyText, showActionsTab, type ActionsReady } from '../src/lib/remote/actions.ts';
import type { TelemetryAlert } from '../src/lib/contract/telemetry.ts';
import { passphraseHelp } from '../src/lib/telemetry.ts';

const KD = new Uint8Array(32).fill(7);
const PAIRED = { device: '0011223344556677', key: hex(KD) };

/** A stand-in PC: one-time challenges, the session MAC, each request's signature and counter.
 *  `refuseRequests`: every signed request gets 401 while sessions still open. */
function pc(opts: { removed?: boolean; dropSessionOnce?: boolean; refuseRequests?: boolean; openStream?: boolean; actions?: ActionsReady; pressAnswer?: number | 'bad' } = {}) {
  const log: string[] = [];
  const challenges = new Set<string>();
  let issued = 0;
  let ks: Uint8Array | null = null;
  let sid = '';
  let last = 0;
  let dropped = false;
  let opened = 0;
  const fetch = async (url: string, init: RequestInit = {}) => {
    const path = new URL(url).pathname;
    const body = typeof init.body === 'string' ? init.body : '';
    const json = (status: number, v: unknown) => new Response(JSON.stringify(v), { status, headers: { 'Content-Type': 'application/json' } });
    if (path === '/api/session/challenge') {
      const c = `challenge-${++issued}`;
      challenges.add(c);
      return json(200, { challenge: c });
    }
    if (path === '/api/session') {
      const b = JSON.parse(body);
      if (!challenges.delete(b.challenge)) return json(409, { error: 'challenge_stale' });
      const want = hex(hmacSha256(KD, utf8(`open|${b.nonce}|${b.challenge}`)));
      if (opts.removed || b.mac !== want || b.device !== PAIRED.device) return json(401, { error: 'unauthorized' });
      opened++;
      sid = `S${opened}`.padEnd(22, 'x');
      ks = sessionKey(KD, b.nonce, 'server-nonce-0001');
      last = 0;
      return json(200, { sid, server_nonce: 'server-nonce-0001' });
    }
    const auth = (init.headers as Record<string, string>)?.Authorization ?? '';
    const n = Number(/n=(\d+)/.exec(auth)?.[1] ?? 0);
    if (opts.dropSessionOnce && !dropped && path.startsWith('/api/c/')) {
      dropped = true;
      ks = null;
    }
    if (opts.refuseRequests || !ks || auth !== authorization(ks, init.method ?? 'GET', path, sid, n, utf8(body)) || n <= last) return json(401, { error: 'unauthorized' });
    last = n;
    log.push(`${init.method} ${path} n=${n}`);
    const ready = opts.actions ?? 'device_off';
    if (path === '/api/me') return json(200, { name: 'Test tablet', actions: ready });
    if (path === '/api/c/telemetry_actions') {
      return ready === 'ready' ? json(200, { actions: [{ action_name: 'v_lights', category: 'lights' }], pc_only: ['v_self_destruct'] }) : json(403, { error: 'actions_off', reason: ready });
    }
    if (path === '/api/c/telemetry_trigger') {
      log.push(`body ${body}`);
      if (ready !== 'ready') return json(403, { error: 'actions_off', reason: ready });
      if (opts.pressAnswer === 429) return json(429, { error: 'rate_limited' });
      if (opts.pressAnswer === 'bad') return new Response('not json', { status: 200 });
      const b = JSON.parse(body);
      if (b.action === 'v_self_destruct') return json(403, { error: 'pc_only' });
      return json(200, { action: b.action, outcome: { status: 'OK', message: '' }, refused: null, error: null });
    }
    if (path === '/api/events') {
      const text = 'event: telemetry\ndata: {"session":3,"status":null}\n\n: keep-alive\n\n';
      if (opts.openStream) {
        // A stream that stays open until the page aborts it.
        const body = new ReadableStream({
          start(c) {
            c.enqueue(utf8(text));
            init.signal?.addEventListener('abort', () => c.error(new DOMException('aborted', 'AbortError')));
          },
        });
        return new Response(body, { status: 200, headers: { 'Content-Type': 'text/event-stream' } });
      }
      return new Response(text, { status: 200, headers: { 'Content-Type': 'text/event-stream' } });
    }
    return json(200, { ok: path });
  };
  return { fetch: fetch as unknown as typeof globalThis.fetch, log, opened: () => opened };
}

test('served views are signed with a rising counter; others are refused before sending', async () => {
  const s = pc();
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => assert.fail('still paired'), fetch: s.fetch });
  assert.equal(t.kind, 'remote');
  assert.deepEqual(await t.call('telemetry_status', {} as never), { ok: '/api/c/telemetry_status' });
  await Promise.all([t.call('telemetry_usage', {} as never), t.call('telemetry_sessions', {} as never), t.call('telemetry_missions', {} as never)]);
  assert.deepEqual(
    s.log.map((l) => l.split(' n=')[1]),
    ['1', '2', '3', '4'],
  );
  for (const cmd of ['telemetry_trigger', 'telemetry_start', 'telemetry_configure', 'save_settings', 'lan_status']) {
    await assert.rejects(t.call(cmd as never, {} as never), (e: { code: string }) => e.code === 'not-implemented', cmd);
  }
  assert.equal(s.log.length, 4, 'nothing unserved was sent');
});

test('a lost session is opened again once; a removed device goes back to pairing', async () => {
  const s = pc({ dropSessionOnce: true });
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => assert.fail('still paired'), fetch: s.fetch });
  assert.deepEqual(await t.call('telemetry_status', {} as never), { ok: '/api/c/telemetry_status' });
  assert.equal(s.opened(), 2);

  let unpaired = 0;
  const gone = pc({ removed: true });
  const t2 = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => unpaired++, fetch: gone.fetch });
  await assert.rejects(t2.call('telemetry_status', {} as never));
  await assert.rejects(t2.call('telemetry_status', {} as never));
  assert.equal(unpaired, 1);
});

test('requests refused with a fresh session are an error; only /api/session answering 401 unpairs', async () => {
  const s = pc({ refuseRequests: true });
  let unpaired = 0;
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => unpaired++, fetch: s.fetch });
  for (let i = 0; i < 3; i++) {
    await assert.rejects(t.call('telemetry_status', {} as never), (e: { code: string }) => e.code === 'internal');
  }
  assert.equal(unpaired, 0, 'the key is kept');
  assert.equal(s.opened(), 6, 'a fresh session each time');
});

test('events come from the signed stream; comments are skipped', async () => {
  const s = pc();
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: s.fetch });
  const got: unknown[] = [];
  const stop = await t.onTelemetry((e) => got.push(e));
  for (let i = 0; i < 50 && got.length === 0; i++) await new Promise((r) => setTimeout(r, 10));
  stop();
  assert.deepEqual(got[0], { session: 3, status: null });
  assert.ok(s.log[0].startsWith('GET /api/events'));
});

test('the stream reports up and dropped for the reconnect banner', async () => {
  const s = pc();
  const link: boolean[] = [];
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, onLink: (up) => link.push(up), fetch: s.fetch });
  // The stand-in's stream ends at once: up, then dropped.
  const stop = await t.onTelemetry(() => {});
  for (let i = 0; i < 50 && link.length < 2; i++) await new Promise((r) => setTimeout(r, 10));
  stop();
  assert.deepEqual(link.slice(0, 2), [true, false]);
});

test('while the stream is up the page reads the status again (the PC sets lan_note after it opened)', async () => {
  const s = pc({ openStream: true });
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: s.fetch });
  const reads: string[] = [];
  const off = await t.onTelemetryStatus((e) => reads.push(e.from));
  const stop = await t.onTelemetry(() => {});
  await new Promise((r) => setTimeout(r, STATUS_FIRST_MS + 300));
  assert.deepEqual(reads, ['pc'], 'one read soon after the stream came up');
  stop();
  off();
  await new Promise((r) => setTimeout(r, 50));
  // Not another window's label: the store reads (quietly) on it.
  const store = readFileSync(new URL('../src/lib/stores/telemetry.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /if \(e\.from !== me\) void this\.load\(e\.from === 'pc'\)/);
});

test('reconnect waits 1, 2, 5, then 10 s', () => {
  assert.deepEqual([0, 1, 2, 3, 4, 9].map(reconnectDelay), [1000, 2000, 5000, 10_000, 10_000, 10_000]);
  assert.equal(RECONNECT_MS.length, 4);
});

test('the standby on a paired device has no Start, no Open Settings and none of the setup steps', () => {
  const steps = [{ id: 'line', label: 'USER.cfg line', state: 'problem', text: 'missing' }] as never;
  const stopped = remoteHero({ tone: 'muted', title: 'Stopped', detail: 'Not reading the game.', action: 'start', steps });
  assert.deepEqual(stopped, { tone: 'muted', title: 'Stopped', detail: STOPPED_ON_DEVICE, action: null, steps: [] });
  // The PC said why it does not stream for the device.
  const stoppedHero = { tone: 'muted', title: 'Stopped', detail: 'Not reading the game.', action: 'start', steps } as const;
  assert.equal(remoteHero(stoppedHero, 'no_line')?.detail, LAN_NOTES.no_line);
  assert.equal(remoteHero(stoppedHero, 'start_failed')?.detail, LAN_NOTES.start_failed);
  assert.equal(remoteHero(stoppedHero, 'unknown')?.detail, STOPPED_ON_DEVICE);
  assert.equal(lanNoteOf({ lan_note: 'no_line' }), 'no_line');
  assert.equal(lanNoteOf({ lan_note: null }), null);
  assert.equal(lanNoteOf(null), null);
  assert.ok(!STOPPED_ON_DEVICE.includes('Start it on the PC'));
  // No setup step or file name of the PC's on the paired page (render-remote.cjs checks it too).
  for (const t of Object.values(LAN_NOTES)) assert.doesNotMatch(t, /USER\.cfg|Setup steps|Open Settings/, t);
  // Another standby with a Start button keeps its own words.
  assert.equal(remoteHero({ tone: 'destructive', title: 'Cannot read this build', detail: 'No schema.', action: 'start', steps }, 'no_line')?.detail, 'No schema. Start it on the PC.');
  assert.equal(remoteHero({ tone: 'warning', title: 'Off', detail: '', action: 'settings', steps: [] })?.detail, 'Change it in Settings on the PC.');
  const waiting = { tone: 'info', title: 'Waiting', detail: 'For the game.', action: null, steps: [] } as const;
  assert.deepEqual(remoteHero({ ...waiting, steps: [] }), waiting);
  assert.equal(remoteHero(null), null);
  // A refused passphrase is typed on the PC, never on the device.
  const refused = remoteHero({ tone: 'warning', title: 'Refused', detail: passphraseHelp(['USER.cfg']), action: null, steps: [] });
  assert.ok(refused?.detail.includes('type it on the PC') && !refused.detail.includes('below'), refused?.detail);
});

test('parseSse keeps a partial event for later', () => {
  const p = parseSse('event: telemetry\ndata: {"a":1}\n\nevent: telemetry\ndata: {"a"');
  assert.deepEqual(p.events, [{ event: 'telemetry', data: '{"a":1}' }]);
  assert.equal(p.rest, 'event: telemetry\ndata: {"a"');
  assert.deepEqual(parseSse(': hi\r\n\r\n').events, []);
});

test('before pairing nothing is called', async () => {
  const t = unpairedTransport();
  await assert.rejects(t.call('telemetry_status', {} as never), (e: { code: string }) => e.code === 'not-implemented');
});

test('the served list matches the PC and never holds a game action', () => {
  const rs = readFileSync(new URL('../src-tauri/src/lan/project.rs', import.meta.url), 'utf8');
  const block = rs.slice(rs.indexOf('pub const REMOTE_SERVED'), rs.indexOf('];', rs.indexOf('pub const REMOTE_SERVED')));
  const names = [...block.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
  assert.deepEqual(names, [...REMOTE_SERVED]);
  assert.ok(!(REMOTE_SERVED as readonly string[]).includes('telemetry_trigger'));
  // A press goes only through the transport's `actions.press` (the Actions page): no other
  // file of the paired page names the trigger route, and none uses the PC's ActionsPanel.
  for (const f of [
    '../src/RemoteApp.svelte',
    '../src/components/remote/RemoteBar.svelte',
    '../src/components/remote/RemoteFullscreen.svelte',
    '../src/components/remote/RemotePair.svelte',
    '../src/components/telemetry/display/ActionsPad.svelte',
    '../src/lib/actionsPad.ts',
    '../src/components/remote/RemoteDevice.svelte',
    '../src/components/remote/RemoteAlerts.svelte',
    '../src/components/telemetry/display/DisplayShell.svelte',
  ]) {
    const src = readFileSync(new URL(f, import.meta.url), 'utf8');
    assert.doesNotMatch(src, /telemetry_trigger|ActionsPanel/, f);
  }
  const t = readFileSync(new URL('../src/lib/remote/transport.ts', import.meta.url), 'utf8');
  assert.equal(t.match(/\/api\/c\/telemetry_trigger/g)?.length, 1, 'one press route, in actions.press');
  assert.doesNotMatch(t, /hold_ms/, 'a device never holds');
});

test('actions: the PC decides; a press is one action only, signed like the rest', async () => {
  const off = pc();
  const t0 = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: off.fetch });
  assert.deepEqual(await t0.actions.me(), { name: 'Test tablet', actions: 'device_off' });
  assert.equal(await t0.actions.list(), null);
  assert.deepEqual(await t0.actions.press('v_lights'), { kind: 'off', reason: 'device_off' });

  const on = pc({ actions: 'ready' });
  const t = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: on.fetch });
  assert.deepEqual(await t.actions.list(), { actions: [{ action_name: 'v_lights', category: 'lights' }], pc_only: ['v_self_destruct'] });
  assert.equal((await t.actions.press('v_lights')).kind, 'answer');
  assert.ok(on.log.includes('body {"action":"v_lights"}'), on.log.join('\n'));
  // A dangerous action: the PC keeps it, and the page sends no confirmation that could count.
  assert.deepEqual(await t.actions.press('v_self_destruct'), { kind: 'pc_only' });
  assert.ok(!on.log.some((l) => l.includes('confirm')), on.log.join('\n'));
  // Every request of the page went out signed, the counter rising.
  const ns = on.log.filter((l) => l.includes(' n=')).map((l) => Number(l.split(' n=')[1]));
  assert.deepEqual(
    ns,
    [...ns].sort((a, b) => a - b),
  );

  const busy = pc({ actions: 'ready', pressAnswer: 429 });
  const tb = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: busy.fetch });
  assert.deepEqual(await tb.actions.press('v_lights'), { kind: 'limited', inFlight: false });

  // A 200 whose body is not JSON: a failed press, never a thrown one.
  const bad = pc({ actions: 'ready', pressAnswer: 'bad' });
  const tx = createRemoteTransport({ base: 'http://192.168.1.20:8766', paired: PAIRED, onUnpaired: () => {}, fetch: bad.fetch });
  assert.deepEqual(await tx.actions.press('v_lights'), { kind: 'failed' });
});

test('the Actions tab and its reasons', () => {
  assert.equal(showActionsTab(null), false);
  assert.equal(showActionsTab('device_off'), false);
  for (const r of ['ready', 'game_actions_off', 'not_running'] as const) assert.equal(showActionsTab(r), true, r);
  assert.equal(readyText('ready'), null);
  assert.match(readyText('device_off') ?? '', /off for this device/);
  assert.match(readyText('game_actions_off') ?? '', /Allow game actions/);
  assert.match(readyText('not_running') ?? '', /not running/);
  assert.equal(parseReady('nonsense'), 'device_off', 'an unknown answer allows nothing');
  const sent = pressFeedback('v_lights', { kind: 'answer', answer: { action: 'v_lights', outcome: { status: 'OK', message: '' }, refused: null, error: null } });
  assert.deepEqual([sent.word, sent.ok], ['Sent', true]);
  const refused = pressFeedback('v_lights', { kind: 'answer', answer: { action: 'v_lights', outcome: null, refused: { reason: 'debounced', message: 'pressed too soon' }, error: null } });
  assert.deepEqual([refused.word, refused.ok], ['Not sent', false]);
  assert.match(refused.text, /pressed too soon/);
  assert.match(pressFeedback('v_lights', { kind: 'off', reason: 'not_running' }).text, /not running/);
  assert.match(pressFeedback('v_lights', { kind: 'limited', inFlight: true }).text, /still waits/);
  assert.match(pressFeedback('v_self_destruct', { kind: 'pc_only' }).text, /on the PC only/);
});

test('the demo PC answers its state', async () => {
  const d = demoActionsApi('Test phone', 'not_running', { actions: [], pc_only: [] });
  assert.deepEqual(await d.me(), { name: 'Test phone', actions: 'not_running' });
  assert.equal(await d.list(), null);
  assert.deepEqual(await d.press('v_lights'), { kind: 'off', reason: 'not_running' });
});

test('alert banners: newest first, one per rule, sound-only ones none, gone ones drop', () => {
  const a = (rule: string, severity: TelemetryAlert['severity'], extra: Partial<TelemetryAlert> = {}): TelemetryAlert => ({
    rule,
    severity,
    text: rule,
    speech: null,
    sound: null,
    value: null,
    at_ms: 0,
    test: false,
    plan: null,
    pc_sound: false,
    sound_only: false,
    ...extra,
  });
  let b = takeBanners([], [a('fuel', 'warn'), a('event:x', 'info', { sound_only: true })], 1000);
  assert.deepEqual(
    b.map((x) => [x.rule, x.until]),
    [['fuel', 1000 + BANNER_MS.warn]],
  );
  b = takeBanners(b, [a('shields', 'critical'), a('fuel', 'warn', { text: 'again' })], 2000);
  assert.deepEqual(
    b.map((x) => x.rule),
    ['fuel', 'shields'],
  );
  assert.equal(b[0].text, 'again');
  b = takeBanners(b, [a('one', 'info'), a('two', 'info')], 3000);
  assert.equal(b.length, BANNERS_MAX);
  assert.deepEqual(takeBanners(b, [], 3000 + BANNER_MS.critical + 1), []);
});

test('a refused pairing step says why: one sentence per reason, never the code', async () => {
  const res = (status: number, body: unknown, headers: Record<string, string> = {}) =>
    new Response(typeof body === 'string' ? body : JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json', ...headers } });
  const reasons = ['expired', 'no_window', 'bad_code', 'locked', 'bad_request', 'not_allowed_origin'] as const;
  const seen = new Set<string>();
  for (const r of reasons) {
    const f = await pairRefusal(res(403, { error: 'pairing_refused', reason: r }));
    assert.equal(f.reason, r);
    for (const via of ['qr', 'code'] as const) seen.add(pairFailText(f, via));
  }
  assert.equal((await pairRefusal(res(409, { error: 'pairing_busy', reason: 'busy' }))).reason, 'busy');
  const limited = await pairRefusal(res(429, { error: 'too_many_failures', reason: 'rate_limited', retry_after: 42 }, { 'Retry-After': '42' }));
  assert.equal(limited.reason, 'rate_limited');
  assert.match(pairFailText(limited, 'qr'), /Wait 42 s/);
  // An older PC (no reason): by status.
  assert.equal((await pairRefusal(res(409, { error: 'pairing_busy' }))).reason, 'busy');
  assert.equal((await pairRefusal(res(415, 'Content-Type must be application/json'))).reason, 'bad_request');
  const odd = await pairRefusal(res(500, { error: 'internal' }));
  assert.equal(odd.reason, 'status');
  assert.match(pairFailText(odd, 'qr'), /answered 500/);
  // Distinct sentences, none the old catch-all.
  assert.ok(seen.size >= reasons.length + 3, 'qr and code differ for expired, bad_code and bad_request');
  for (const t of seen) assert.ok(!t.startsWith('Pairing did not work. Ask'), t);
  assert.match(pairFailText(new PairFailure('declined'), 'qr'), /^The PC declined this device\. To try again, press Pair a device on the PC/);
});

test('every refusal sentence says what to do next, in the PC\'s words, in both ways of pairing', () => {
  const all: PairReason[] = ['expired', 'no_window', 'bad_code', 'busy', 'declined', 'locked', 'rate_limited', 'bad_request', 'not_allowed_origin', 'network', 'browser', 'status'];
  for (const r of all) {
    for (const via of ['qr', 'code'] as const) {
      const t = pairFailText(new PairFailure(r, { status: 500 }), via);
      assert.match(t, /\b(Press|Scan|scan|type|Type|Wait|Check|Open|Try|Use)\b/, `${r}/${via}: ${t}`);
      // The PC's button is "New code"; the old wording is gone.
      assert.doesNotMatch(t, /Show a new code|Ask for a new code|Reload this page/, `${r}/${via}`);
    }
  }
  // After a time-out the PC shows "Code expired" and New code, not a code to type.
  assert.match(pairFailText(new PairFailure('expired'), 'code'), /Press New code on the PC, then type the code it shows/);
  // Reloading drops a QR link's secret: bad_request never says reload, and differs by way.
  assert.match(pairFailText(new PairFailure('bad_request'), 'qr'), /scan the QR code on the PC again/);
  assert.match(pairFailText(new PairFailure('bad_request'), 'code'), /type the code again/);
  // Wrong codes may have closed the window: no_window says that too.
  assert.match(pairFailText(new PairFailure('no_window'), 'code'), /closed after wrong codes/);
});

test('the device name is cleaned as the PC cleans it: emoji joiners and variation selectors dropped, whole characters', () => {
  assert.equal(cleanDeviceName('  Pixel\u00a07  '), 'Pixel 7');
  assert.equal(cleanDeviceName('Phone \u2764\ufe0f'), 'Phone \u2764');
  assert.equal(cleanDeviceName('\u{1F468}\u200d\u{1F469} tab'), '\u{1F468}\u{1F469} tab');
  assert.equal(cleanDeviceName('a\u0007b\u202ec'), 'abc');
  assert.equal(cleanDeviceName('\u200b\ufe0f'), '', 'nothing visible left');
  // 32 characters, never half a surrogate pair.
  const long = '\u{1F600}'.repeat(40);
  const c = cleanDeviceName(long);
  assert.equal([...c].length, NAME_MAX);
  assert.ok(!/[\ud800-\udbff](?![\udc00-\udfff])/.test(c), 'no lone high surrogate');
  const pair = readFileSync(new URL('../src/components/remote/RemotePair.svelte', import.meta.url), 'utf8');
  assert.match(pair, /const cleanName = \$derived\(cleanDeviceName\(name\)\)/);
});

test('a client-side failure names only the kind of exception', () => {
  const net = pairFailureOf(new TypeError('Failed to fetch secret-ABCD-2345'));
  assert.equal(net.reason, 'network');
  assert.equal(net.errorName, 'TypeError');
  const t = pairFailText(net, 'code');
  assert.match(t, /Could not reach the PC/);
  assert.ok(!t.includes('ABCD') && !t.includes('Failed to fetch') && !t.includes('TypeError'), t);
  const other = pairFailureOf(new ReferenceError('crypto is not defined'));
  assert.equal(other.reason, 'browser');
  assert.doesNotMatch(pairFailText(other, 'qr'), /ReferenceError|crypto/);
  assert.equal(pairFailureOf('x').reason, 'browser');
});

test('a QR link opened again in the open tab is read (fragment change, no reload)', () => {
  const app = readFileSync(new URL('../src/RemoteApp.svelte', import.meta.url), 'utf8');
  assert.match(app, /let secret = \$state\(firstSecret \?\? loadSecret\(tab, Date\.now\(\)\)\)/);
  assert.match(app, /addEventListener\('hashchange', onHash\)/);
  assert.match(app, /removeEventListener\('hashchange', onHash\)/);
  const pair = readFileSync(new URL('../src/components/remote/RemotePair.svelte', import.meta.url), 'utf8');
  assert.match(pair, /const f = pairFailureOf\(err\);[\s\S]*error = pairFailText\(f, how\)/);
});

test('remote view: the full screen button only where the browser has the Fullscreen API', () => {
  // iPhone Safari: no `document.fullscreenEnabled` at all; a browser that forbids it: false.
  for (const e of [undefined, false, null, 'true', 1]) assert.equal(fullscreenButton(e, false).show, false, String(e));
  assert.deepEqual(fullscreenButton(true, false), { show: true, label: 'Full screen', pressed: false });
  assert.deepEqual(fullscreenButton(true, true), { show: true, label: 'Exit full screen', pressed: true });
  // Not a window control's word (the render checks the paired page has none of those).
  for (const a of [false, true]) assert.doesNotMatch(fullscreenButton(true, a).label, /Fullscreen/);
  assert.ok(FULLSCREEN_REFUSED.length < 40);
  // A failed exit says it did not close, a failed request that it did not open.
  assert.equal(fullscreenFailText(false), FULLSCREEN_REFUSED);
  assert.equal(fullscreenFailText(true), FULLSCREEN_EXIT_FAILED);
  assert.match(FULLSCREEN_EXIT_FAILED, /did not close/);
  assert.ok(FULLSCREEN_EXIT_FAILED.length < 40);
});

test('remote view: removal or a new pairing clears the edge frame and banners (no replay)', () => {
  const app = readFileSync(new URL('../src/RemoteApp.svelte', import.meta.url), 'utf8');
  const fn = (name: string) => app.slice(app.indexOf(`function ${name}(`), app.indexOf('\n  }\n', app.indexOf(`function ${name}(`)));
  assert.match(fn('onRemoved'), /frameFire = null;/);
  assert.match(fn('onRemoved'), /banners = \[\];/);
  assert.match(fn('onPaired'), /frameFire = null;/);
  // A late event after removal shows nothing.
  assert.match(app, /const onAlerts = \(list: TelemetryAlert\[\], sent: number \| null = null\) => \{\s*\/\/[^\n]*\n\s*if \(removed\) return;/);
  // "Pair again" is a fresh page.
  assert.match(fn('unpair'), /window\.location\.replace/);
});
