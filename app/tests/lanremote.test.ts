// LAN view's paired-page transport (src/lib/remote/transport.ts) against a stand-in PC: only
// served views are called, every request is signed with a rising counter, a lost session is
// opened again once, a removed device goes back to pairing, and events are read from the
// stream. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { hex, hmacSha256, utf8 } from '../src/lib/remote/hmac.ts';
import { authorization, sessionKey } from '../src/lib/remote/protocol.ts';
import { REMOTE_SERVED, createRemoteTransport, parseSse, unpairedTransport } from '../src/lib/remote/transport.ts';
import { RECONNECT_MS, reconnectDelay, remoteHero } from '../src/lib/remote/view.ts';
import { passphraseHelp } from '../src/lib/telemetry.ts';

const KD = new Uint8Array(32).fill(7);
const PAIRED = { device: '0011223344556677', key: hex(KD) };

/** A stand-in PC: one-time challenges, the session MAC, each request's signature and counter.
 *  `refuseRequests`: every signed request gets 401 while sessions still open. */
function pc(opts: { removed?: boolean; dropSessionOnce?: boolean; refuseRequests?: boolean } = {}) {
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
    if (path === '/api/events') {
      const text = 'event: telemetry\ndata: {"session":3,"status":null}\n\n: keep-alive\n\n';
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

test('reconnect waits 1, 2, 5, then 10 s', () => {
  assert.deepEqual([0, 1, 2, 3, 4, 9].map(reconnectDelay), [1000, 2000, 5000, 10_000, 10_000, 10_000]);
  assert.equal(RECONNECT_MS.length, 4);
});

test('the standby on a paired device has no Start, no Open Settings and none of the setup steps', () => {
  const steps = [{ id: 'line', label: 'USER.cfg line', state: 'problem', text: 'missing' }] as never;
  const stopped = remoteHero({ tone: 'muted', title: 'Stopped', detail: 'Not reading the game.', action: 'start', steps });
  assert.deepEqual(stopped, { tone: 'muted', title: 'Stopped', detail: 'Not reading the game. Start it on the PC.', action: null, steps: [] });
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
  // The paired page never calls a press: no trigger, no ActionsPanel in its files.
  for (const f of ['../src/RemoteApp.svelte', '../src/components/remote/RemoteBar.svelte', '../src/components/remote/RemotePair.svelte', '../src/lib/remote/transport.ts', '../src/components/telemetry/display/DisplayShell.svelte']) {
    const src = readFileSync(new URL(f, import.meta.url), 'utf8');
    assert.doesNotMatch(src, /trigger|ActionsPanel/, f);
  }
});
