// Telemetry relay: the TS mock (mock-relay.ts) against the Rust mock's samples. It must be
// off by default, never treat its synthetic stream as live, never turn anything on from a
// join link and never hand a secret back. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { DEMO_JOIN_LINK, createRelayMock, label, parseAddress, parseJoinLink } from '../src/lib/contract/mock-relay.ts';
import { watchJoinLinks } from '../src/lib/relay.ts';
import type { RelayLinkCheck, RelayPendingLink, RelayStatus, RelayTeam } from '../src/lib/contract/relay.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const TOKEN =
  'eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMDAwMDAwMDAwMDAwMDAwMDEiLCJuYW1lIjoiVGVzdCBQaWxvdCIsImlhdCI6MSwiZXhwIjo0MTAyNDQ0ODAwLCJhdXRoIjoxLCJ0eXAiOiJjbGllbnQifQ.c3ludGhldGljLW5vdC1zaWduZWQ';
const EXPIRED =
  'eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMDAwMDAwMDAwMDAwMDAwMDEiLCJuYW1lIjoiVGVzdCBQaWxvdCIsImlhdCI6MSwiZXhwIjoxMDAwLCJhdXRoIjoxLCJ0eXAiOiJjbGllbnQifQ.c3ludGhldGljLW5vdC1zaWduZWQ';
const INVITE = '0123456789abcdef0123456789abcdef';
const LINK = `starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=${INVITE}`;
const PASSWORD = 'synthetic-room-pass-4711';

class Fail extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

function mock(telemetry = false) {
  const log: string[] = [];
  const m = createRelayMock(
    { status: samples.relay_status as RelayStatus, sharing: samples.relay_status_sharing as RelayStatus },
    {
      fail: (code, message) => {
        throw new Fail(code, message);
      },
      log: (s) => log.push(s),
      telemetryOn: () => telemetry,
    },
  );
  return { h: m.handlers, log };
}

const none = {} as Record<string, never>;
const groups = (on: string[]) => Object.fromEntries(['ship', 'pilot', 'flight', 'location', 'crime', 'contract', 'shard'].map((g) => [g, on.includes(g)])) as RelayStatus['settings']['groups'];

test('off by default, as the Rust mock', async () => {
  const { h } = mock();
  const s = (await h.relay_status(none)) as RelayStatus;
  assert.deepEqual(s, samples.relay_status);
  assert.equal(s.settings.enabled, false);
  assert.equal(s.settings.address, '');
  assert.ok(s.groups.every((g) => !g.on && !g.sends));
});

test('saving settings answers like the Rust mock, and the synthetic stream is never live', async () => {
  const { h } = mock(false);
  await h.set_relay_settings({ req: { settings: { enabled: true, address: 'wss://relay.example.org', room: 'alpha', member_name: 'Test Pilot', groups: groups(['ship', 'location']), team: false }, password: PASSWORD } });
  const s = (await h.relay_sign_in(none)) as RelayStatus;
  assert.deepEqual(s, samples.relay_sign_in);
  const on = mock(true);
  await on.h.set_relay_settings({ req: { settings: { enabled: true, address: 'wss://relay.example.org', room: 'alpha', member_name: null, groups: groups(['ship']), team: false }, password: PASSWORD } });
  const t = (await on.h.relay_sign_in(none)) as RelayStatus;
  assert.deepEqual(t.blocked_by, ['not_live']);
  assert.equal(t.publisher.state, 'off');
  assert.equal(t.preview, null);
});

test('a join link is shown, then saved without turning anything on', async () => {
  const { h, log } = mock(true);
  const check = (await h.relay_parse_link({ req: { link: LINK } })) as RelayLinkCheck;
  assert.deepEqual(check, samples.relay_parse_link);
  const s = (await h.relay_accept_join({ req: { link: LINK } })) as RelayStatus;
  assert.deepEqual(s.settings, samples.relay_accept_join.settings);
  assert.equal(s.settings.enabled, false);
  assert.ok(Object.values(s.settings.groups).every((v) => !v));
  assert.equal(s.sign_in.signed_in, false);
  assert.equal(s.door, 'invite');
  const text = JSON.stringify([check, s, log]);
  assert.ok(!text.includes(INVITE));
  assert.ok(!log.join().includes('alpha'));
});

test('bad links are refused with the Rust reasons', () => {
  const r = parseJoinLink('https://relay.example.org/#room=alpha') as RelayLinkCheck;
  assert.deepEqual(r, samples.relay_parse_link_refused);
  const cases: [string, string][] = [
    ['starorg-codex://relay/join?relay=https%3A%2F%2Fa.example.org&room=a&invite=' + INVITE, 'missing'],
    ['starorg-codex://relay/join?v=2&relay=https%3A%2F%2Fa.example.org&room=a&invite=' + INVITE, 'unsupported_version'],
    ['starorg-codex://relay/join?v=1&v=1&relay=https%3A%2F%2Fa.example.org&room=a&invite=' + INVITE, 'duplicate'],
    ['starorg-codex://relay/join?v=1&relay=http%3A%2F%2Fevil.example.org&room=a&invite=' + INVITE, 'bad_relay'],
    ['starorg-codex://relay/join?v=1&relay=https%3A%2F%2Fa.example.org&room=a%E2%80%AEb&invite=' + INVITE, 'bad_room'],
    ['starorg-codex://relay/join?v=1&relay=https%3A%2F%2Fa.example.org&room=a&invite=xyz', 'bad_invite'],
  ];
  for (const [link, reason] of cases) {
    const c = parseJoinLink(link) as RelayLinkCheck;
    assert.equal(c.refused?.reason, reason, link);
  }
});

test('addresses and labels follow the Rust rules', () => {
  assert.deepEqual(parseAddress(' wss://Relay.Example.org:443/ '), { origin: 'https://relay.example.org', host: 'relay.example.org' });
  assert.deepEqual(parseAddress('ws://127.0.0.1:8080'), { origin: 'http://127.0.0.1:8080', host: '127.0.0.1' });
  for (const bad of ['', 'relay.example.org', 'ws://relay.example.org', 'wss://relay.example.org/ws', 'wss://u:p@relay.example.org']) {
    assert.ok('error' in parseAddress(bad), bad);
  }
  assert.equal(label(' Night Ops '), 'Night Ops');
  assert.equal(label('a‮b'), null);
  assert.equal(label('a'.repeat(33)), null);
});

test('pasted tokens: checked, bound to the relay, never answered back', async () => {
  const { h, log } = mock();
  await assert.rejects(async () => h.relay_paste_token({ req: { token: TOKEN } }), (e: Fail) => e.code === 'invalid');
  await h.set_relay_settings({ req: { settings: { enabled: false, address: 'wss://relay.example.org', room: 'alpha', member_name: null, groups: groups([]), team: false }, password: null } });
  await assert.rejects(async () => h.relay_paste_token({ req: { token: EXPIRED } }), (e: Fail) => e.code === 'invalid' && !e.message.includes(EXPIRED));
  const s = (await h.relay_paste_token({ req: { token: `Bearer ${TOKEN}` } })) as RelayStatus;
  assert.deepEqual(s.sign_in, samples.relay_paste_token.sign_in);
  assert.ok(!JSON.stringify([s, log]).includes(TOKEN.split('.')[1]));
  const out = (await h.relay_sign_out(none)) as RelayStatus;
  assert.equal(out.sign_in.signed_in, false);
  // Stopping keeps the sign-in; only Sign out removes it.
  await h.relay_sign_in(none);
  await h.set_relay_settings({ req: { settings: { enabled: true, address: 'wss://relay.example.org', room: 'alpha', member_name: null, groups: groups([]), team: false }, password: null } });
  const off = (await h.set_relay_settings({ req: { settings: { enabled: false, address: 'wss://relay.example.org', room: 'alpha', member_name: null, groups: groups([]), team: false }, password: null } })) as RelayStatus;
  assert.equal(off.sign_in.signed_in, true);
});

test('the samples carry no secret', () => {
  // The one exception: the join link the user opened goes back to the window as it came, for
  // acceptJoin after Join. Its invite code is in `link` only, never in the dialog's view.
  assert.equal(samples.relay_pending_link.link, LINK);
  assert.ok(!JSON.stringify(samples.relay_pending_link.check).includes(INVITE));
  const text = JSON.stringify(Object.fromEntries(Object.entries(samples).filter(([k]) => k.includes('relay') && k !== 'relay_pending_link')));
  for (const s of [TOKEN, TOKEN.split('.')[1], INVITE, PASSWORD]) assert.ok(!text.includes(s), s);
});

test('a link that opened the app is held for the dialog, fetched once, and turns nothing on', async () => {
  const log: string[] = [];
  const ctx = { fail: (c: string, msg: string): never => { throw new Error(`${c}: ${msg}`); }, log: (m: string) => log.push(m), telemetryOn: () => false };
  const m = createRelayMock({ status: samples.relay_status, pendingLink: LINK }, ctx);
  const none = {} as Record<string, never>;
  const p = await m.handlers.relay_pending_link(none);
  assert.equal(p?.link, LINK);
  assert.equal(p?.check.join?.host, 'relay.example.org');
  assert.ok(!JSON.stringify(p?.check).includes(INVITE));
  assert.equal(await m.handlers.relay_pending_link(none), null, 'cleared when fetched');
  const s = (await m.handlers.relay_status(none)) as RelayStatus;
  assert.equal(s.settings.enabled, false);
  assert.equal(s.settings.address, '');
  assert.equal(s.door, null);
  const d = createRelayMock({ status: samples.relay_status, pendingLink: LINK }, ctx);
  assert.equal(await d.handlers.relay_dismiss_link(none), null);
  assert.equal(await d.handlers.relay_pending_link(none), null, 'cleared when dismissed');
});

/** The store's link source over a mock, as App.svelte wires it (`?relaylink=1`). */
function linkSource(m: ReturnType<typeof createRelayMock>) {
  return {
    pendingLink: async () => (await m.handlers.relay_pending_link({} as Record<string, never>)) as RelayPendingLink | null,
    onRelayLink: async (cb: () => void) => m.onRelayLink(cb),
  };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

test('a link that opened the app reaches the confirm dialog: at start and while running', async () => {
  const ctx = { fail: (c: string, msg: string): never => { throw new Error(`${c}: ${msg}`); }, log: () => {}, telemetryOn: () => true };
  // Cold start: the link waits (the event fired before the page loaded).
  const m = createRelayMock({ status: samples.relay_status, pendingLink: DEMO_JOIN_LINK }, ctx);
  const opened: RelayPendingLink[] = [];
  const stop = watchJoinLinks(linkSource(m), (p) => opened.push(p));
  await tick();
  await tick();
  assert.equal(opened.length, 1);
  assert.equal(opened[0].link, DEMO_JOIN_LINK);
  assert.equal(opened[0].check.join?.host, 'relay.example.org');
  // Showing it saved nothing.
  const s = (await m.handlers.relay_status({} as Record<string, never>)) as RelayStatus;
  assert.equal(s.settings.address, '');
  assert.equal(s.settings.enabled, false);
  // The same link clicked again while the app runs arrives again (it was fetched).
  m.deliverLink(DEMO_JOIN_LINK);
  await tick();
  await tick();
  assert.equal(opened.length, 2);
  // An event with nothing waiting opens nothing.
  m.deliverLink(null);
  await tick();
  await tick();
  assert.equal(opened.length, 2);
  // Stopped: no more dialogs.
  stop();
  await tick();
  m.deliverLink(DEMO_JOIN_LINK);
  await tick();
  await tick();
  assert.equal(opened.length, 2);
});

test('a join link for another room turns sharing off instead of sending there', async () => {
  const { h, log } = mock(true);
  await h.set_relay_settings({ req: { settings: { enabled: true, address: 'wss://relay.example.org', room: 'bravo', member_name: null, groups: groups(['ship']), team: false }, password: PASSWORD } });
  const check = (await h.relay_parse_link({ req: { link: LINK } })) as RelayLinkCheck;
  assert.equal(check.join?.replaces, null, 'same relay');
  assert.equal(check.join?.turns_sharing_off, true);
  const s = (await h.relay_accept_join({ req: { link: LINK } })) as RelayStatus;
  assert.equal(s.settings.enabled, false);
  assert.equal(s.settings.room, 'alpha');
  assert.deepEqual(s.settings.groups, groups(['ship']));
  assert.ok(log.some((l) => l.includes('sharing was turned off')));
  // The same room again while on: nothing changes.
  await h.set_relay_settings({ req: { settings: { ...s.settings, enabled: true }, password: null } });
  const again = (await h.relay_parse_link({ req: { link: LINK } })) as RelayLinkCheck;
  assert.equal(again.join?.turns_sharing_off, false);
  assert.equal(((await h.relay_accept_join({ req: { link: LINK } })) as RelayStatus).settings.enabled, true);
});

test('See my team: off by default, made-up teammates while on, help only by a press', async () => {
  let told = 0;
  const m = createRelayMock(
    { status: samples.relay_status as RelayStatus, team: samples.relay_team as RelayTeam },
    {
      fail: (code, message) => {
        throw new Fail(code, message);
      },
      log: () => {},
      telemetryOn: () => true,
    },
  );
  const stop = m.onRelayTeam(() => told++);
  const h = m.handlers;
  assert.deepEqual(await h.relay_team(none), samples.relay_team_off);
  assert.throws(() => h.relay_need_help({ req: { on: true } }), /Start sharing to call for help\./);
  const settings = { enabled: false, address: 'wss://relay.example.org', room: 'bravo', member_name: null, groups: groups([]) };
  const s = (await h.set_relay_settings({ req: { settings: { ...settings, team: true }, password: PASSWORD } })) as RelayStatus;
  assert.equal(s.settings.team && s.team.on, true);
  assert.equal(told, 1);
  assert.deepEqual(await h.relay_team(none), samples.relay_team);
  assert.ok(!JSON.stringify(s).includes('Juno'), 'the status names nobody');
  assert.ok(((await h.relay_need_help({ req: { on: true } })) as RelayTeam).help.left_s);
  assert.equal(((await h.relay_need_help({ req: { on: false } })) as RelayTeam).help.left_s, null);
  // A join link for another room turns it off, and never on.
  const joined = (await h.relay_accept_join({ req: { link: LINK } })) as RelayStatus;
  assert.equal(joined.settings.team, false);
  assert.deepEqual(await h.relay_team(none), samples.relay_team_off);
  // The plugin off: nobody.
  await h.set_relay_settings({ req: { settings: { ...joined.settings, team: true }, password: null } });
  m.setPlugin(false);
  assert.deepEqual(await h.relay_team(none), samples.relay_team_off);
  stop();
});

test('the mock answers the reconnect question as the app: Reconnect restores, Not now keeps off', async () => {
  const fail = (code: string, message: string): never => {
    throw new Fail(code, message);
  };
  const make = (demo: string) => createRelayMock({ status: samples.relay_status as RelayStatus, sharing: samples.relay_status_sharing as RelayStatus, demo }, { fail, log: () => {}, telemetryOn: () => true });
  const a = make('ask');
  const asked = (await a.handlers.relay_status(none)) as RelayStatus;
  assert.equal(asked.settings.enabled, false);
  assert.equal(asked.ask?.check, 'answers');
  const back = (await a.handlers.relay_answer({ req: { answer: 'reconnect' } })) as RelayStatus;
  assert.equal(back.ask, null);
  assert.equal(back.settings.enabled, true);
  assert.equal(back.settings.team, true);
  await assert.rejects(async () => a.handlers.relay_answer({ req: { answer: 'reconnect' } }), /nothing to reconnect to/);
  const n = make('ask');
  const kept = (await n.handlers.relay_answer({ req: { answer: 'not_now' } })) as RelayStatus;
  assert.equal(kept.ask, null);
  assert.equal(kept.settings.enabled, false);
  assert.equal(kept.settings.team, false);
  assert.equal(kept.settings.room, 'test125');
  const c = make('counting');
  const stayed = (await c.handlers.relay_answer({ req: { answer: 'stay_connected' } })) as RelayStatus;
  assert.deepEqual(stayed.leave, { state: 'stayed' });
  const g = make('ask_closed');
  const gone = (await g.handlers.relay_answer({ req: { answer: 'dismiss' } })) as RelayStatus;
  assert.equal(gone.settings.enabled, false);
  assert.equal(gone.publisher.state, 'off');
  assert.equal(gone.ask, null);
  // A room the relay no longer lists: nothing to reconnect to; Dismiss switches off.
  const nl = make('room_gone');
  await assert.rejects(async () => nl.handlers.relay_answer({ req: { answer: 'reconnect' } }), /nothing to reconnect to/);
  assert.equal(((await nl.handlers.relay_answer({ req: { answer: 'dismiss' } })) as RelayStatus).ask, null);
  // Another room refused (4409): Try again changes nothing, Dismiss switches off.
  const r = make('room_refused');
  assert.equal(((await r.handlers.relay_answer({ req: { answer: 'try_again' } })) as RelayStatus).ask?.check, 'other_room');
  const off = (await r.handlers.relay_answer({ req: { answer: 'dismiss' } })) as RelayStatus;
  assert.equal(off.settings.enabled, false);
  assert.equal(off.publisher.state, 'off');
});

test('the start and leave settings are kept and clamped as the app does', async () => {
  const { h } = mock(true);
  const base = { enabled: false, address: 'wss://relay.example.org', room: 'alpha', member_name: null, groups: groups([]), team: false };
  let s = (await h.set_relay_settings({ req: { settings: { ...base, on_start: 'reconnect', leave_after_min: 40 }, password: null } })) as RelayStatus;
  assert.equal(s.settings.on_start, 'reconnect');
  assert.equal(s.settings.leave_after_min, 15);
  s = (await h.set_relay_settings({ req: { settings: { ...base, on_start: 'ask', leave_after_min: null }, password: null } })) as RelayStatus;
  assert.equal(s.settings.on_start, 'ask');
  assert.equal(s.settings.leave_after_min, null);
  s = (await h.set_relay_settings({ req: { settings: { ...base, on_start: 'ask', leave_after_min: 2 }, password: null } })) as RelayStatus;
  assert.equal(s.settings.leave_after_min, 5);
});
