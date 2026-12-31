// Telemetry relay UI logic (src/lib/relay.ts): the status sentence per connection state, the
// group dependency (flight needs ship), the preview text and the join dialog's model, against
// the Rust mock's samples; and the browser mock's demo states. Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ON_START_OPTIONS, askToastKey, askView, leaveOptions, leaveView, minutesLeft } from '../src/lib/relay.ts';
import { BLOCK_TEXT, JOIN_ONLY_FILLS, JOIN_TURNS_OFF, NOT_SENDING_YET, StatusGate, expiryText, fieldParts, groupRows, indicatorView, joinModel, previewBlocks, publisherView, setupBlock, statusSentence, teamStatus } from '../src/lib/relay.ts';
import { RELAY_DEMO_STATES, demoStatus } from '../src/lib/contract/mock-relay.ts';
import type { RelayBlock, RelayGroups, RelayLinkCheck, RelayPublisher, RelayStatus } from '../src/lib/contract/relay.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const off = samples.relay_status as RelayStatus;
const sharing = samples.relay_status_sharing as RelayStatus;
const groups = (on: string[]) => Object.fromEntries(['ship', 'pilot', 'flight', 'location', 'crime', 'contract', 'shard'].map((g) => [g, on.includes(g)])) as unknown as RelayGroups;

const PUBLISHERS: RelayPublisher[] = [
  { state: 'off' },
  { state: 'connecting' },
  { state: 'waiting' },
  { state: 'connected', room: 'alpha', member: 'Test Pilot', members: null },
  { state: 'needs_sign_in' },
  { state: 'replaced' },
  { state: 'refused', reason: 'wrong room password' },
  { state: 'unreachable', reason: 'the relay did not answer', retry_in_s: 8 },
];

test('every connection state has a plain sentence; Retry only where the user must act', () => {
  for (const p of PUBLISHERS) {
    const v = publisherView(p);
    assert.ok(v.label.length > 0 && v.sentence.endsWith('.'), p.state);
    assert.equal(v.retry, ['replaced', 'refused', 'unreachable'].includes(p.state), p.state);
    assert.equal(v.signIn, p.state === 'needs_sign_in', p.state);
  }
  assert.equal(publisherView(PUBLISHERS[3]!).label, 'Sharing to alpha');
  assert.match(publisherView(PUBLISHERS[6]!).sentence, /wrong room password/);
  assert.match(publisherView(PUBLISHERS[7]!).sentence, /8 s/);
  assert.equal(publisherView(PUBLISHERS[3]!).tone, 'success');
});

test('the status line names the first thing missing, never "relay off" while on', () => {
  const s = statusSentence({ ...off, settings: { ...off.settings, enabled: true }, blocked_by: ['not_live', 'relay_off', 'no_door'] as RelayBlock[] });
  assert.deepEqual(s.blocked, ['not_live', 'no_door']);
  assert.equal(s.view.sentence, `Nothing is sent yet. ${BLOCK_TEXT.not_live}`);
  const shared = statusSentence(sharing);
  assert.deepEqual(shared.blocked, []);
  assert.equal(shared.view.label, 'Sharing to alpha');
  for (const b of Object.keys(BLOCK_TEXT)) assert.ok(BLOCK_TEXT[b as RelayBlock].endsWith('.'));
});

test('Start sharing waits for what the user fills in, not for the game', () => {
  assert.equal(setupBlock(['telemetry_off', 'not_live', 'relay_off', 'no_address', 'no_room'] as RelayBlock[]), 'no_address');
  assert.equal(setupBlock(['not_live', 'relay_off', 'signed_out'] as RelayBlock[]), 'signed_out');
  assert.equal(setupBlock(['not_live', 'relay_off'] as RelayBlock[]), null);
  assert.equal(setupBlock([]), null);
  assert.equal(setupBlock(undefined), null);
});

test('the Live telemetry indicator shows only while the relay is on', () => {
  assert.equal(indicatorView(null), null);
  assert.equal(indicatorView(off), null);
  assert.deepEqual(indicatorView(sharing)?.label, 'Sharing to alpha');
  assert.equal(indicatorView(sharing)?.tone, 'success');
  const blocked = indicatorView({ ...off, settings: { ...off.settings, enabled: true }, blocked_by: ['no_address'] });
  assert.equal(blocked?.tone, 'warning');
  assert.match(blocked!.hint, /relay address/);
  assert.equal(indicatorView({ ...sharing, publisher: { state: 'refused', reason: 'x' } })?.tone, 'destructive');
});

test('flight needs ship, made visible; crime and contract are disabled and say nothing is sent', () => {
  const rows = groupRows(off.groups, groups(['flight']));
  const flight = rows.find((r) => r.group === 'flight')!;
  assert.equal(flight.on, true);
  assert.equal(flight.warn, true);
  assert.match(flight.note!, /until Ship is on/);
  const withShip = groupRows(off.groups, groups(['flight', 'ship'])).find((r) => r.group === 'flight')!;
  assert.equal(withShip.warn, false);
  assert.match(withShip.note!, /only together with Ship/);
  for (const g of ['crime', 'contract']) {
    const r = rows.find((x) => x.group === g)!;
    assert.equal(r.disabled, true);
    assert.equal(r.note, NOT_SENDING_YET);
    assert.deepEqual(r.fields, []);
  }
  // Every field from the backend is listed as is.
  assert.deepEqual(rows.find((r) => r.group === 'ship')!.fields, off.groups.find((g) => g.group === 'ship')!.fields);
  assert.deepEqual(groupRows(null, groups([])), []);
});

test('the preview: nothing when no group sends, the exact JSON otherwise', () => {
  assert.deepEqual(previewBlocks(null, false), { empty: 'Nothing: no group is on.' });
  assert.deepEqual(previewBlocks(sharing.preview, false), { empty: 'Nothing: no group is on.' });
  assert.ok('empty' in previewBlocks(null, true));
  const p = previewBlocks(sharing.preview, true);
  assert.ok('blocks' in p);
  assert.deepEqual(
    p.blocks.map((b) => b.kind),
    ['frame', 'signals', 'session'],
  );
  assert.deepEqual(JSON.parse(p.blocks[0]!.json), sharing.preview!.frame);
  assert.deepEqual(fieldParts('frame:vehicle.state.health'), { kind: 'frame', path: 'vehicle.state.health' });
});

test('expiry text', () => {
  assert.equal(expiryText(null), null);
  assert.equal(expiryText(1000, 2_000_000), 'expired');
  assert.match(expiryText(4102444800, 0)!, /^until /);
});

test('the join dialog: host, room, invite and what it replaces; a refused link shows the reason only', () => {
  const m = joinModel(samples.relay_parse_link as RelayLinkCheck);
  assert.equal(m.kind, 'join');
  if (m.kind !== 'join') return;
  assert.equal(m.host, 'relay.example.org');
  assert.equal(m.room, 'alpha');
  assert.equal(m.hasInvite, true);
  assert.equal(m.replaceText, null);
  assert.match(m.sendsText, /No data is chosen/);
  assert.equal(m.pauseText, null);
  const pausing = joinModel({ join: { ...(samples.relay_parse_link as RelayLinkCheck).join!, turns_sharing_off: true }, refused: null });
  assert.equal(pausing.kind === 'join' && pausing.pauseText, JOIN_TURNS_OFF);
  assert.match(JOIN_TURNS_OFF, /turns it off/);
  assert.match(JOIN_ONLY_FILLS, /does not turn on sharing or choose any data/);
  const replacing = joinModel({ join: { ...(samples.relay_parse_link as RelayLinkCheck).join!, replaces: 'https://relay.example.net', sends: ['ship'] }, refused: null });
  assert.equal(replacing.kind, 'join');
  if (replacing.kind === 'join') {
    assert.match(replacing.replaceText!, /replaces .*relay\.example\.net/);
    assert.match(replacing.sendsText, /Ship/);
  }
  const refused = joinModel(samples.relay_parse_link_refused as RelayLinkCheck);
  assert.deepEqual(Object.keys(refused), ['kind', 'message']);
  assert.equal(refused.kind, 'refused');
  assert.match((refused as { message: string }).message, /not a Star Org Codex relay join link/);
});

test('the browser mock shows every state from the sharing sample', () => {
  for (const name of RELAY_DEMO_STATES) {
    const s = demoStatus(sharing, name);
    assert.ok(s, name);
    assert.equal(JSON.stringify(s).includes('token"'), false);
  }
  const states = new Set(RELAY_DEMO_STATES.map((n) => demoStatus(sharing, n)!.publisher.state));
  for (const p of PUBLISHERS.filter((x) => x.state !== 'off')) assert.ok(states.has(p.state), p.state);
  assert.equal(demoStatus(sharing, 'signing_in')!.sign_in.in_progress, true);
  assert.equal(demoStatus(sharing, 'nope'), null);
});

test('a poll asked before a save never puts the old settings back', () => {
  const g = new StatusGate();
  const before = g.ticket();
  assert.ok(g.fresh(before));
  // A poll is asked, then a switch is saved while it is on its way.
  const poll = g.ticket();
  g.begin();
  assert.ok(!g.fresh(poll), 'dropped while the save runs');
  const during = g.ticket();
  g.end();
  assert.ok(!g.fresh(poll), 'dropped after the save answered');
  assert.ok(!g.fresh(during), 'asked during the save: dropped too');
  // A poll asked after the save is applied.
  assert.ok(g.fresh(g.ticket()));
  // Two saves overlapping: nothing is fresh until both ended.
  const t = g.ticket();
  g.begin();
  g.begin();
  g.end();
  assert.ok(!g.fresh(g.ticket()));
  g.end();
  assert.ok(g.fresh(g.ticket()));
  assert.ok(!g.fresh(t));
});

const seeing = (publisher: RelayPublisher, team: RelayStatus['team'], enabled = false): RelayStatus => ({ ...sharing, settings: { ...sharing.settings, enabled, team: true }, publisher, team });

test('seeing the team alone never reads as sharing, and says so', () => {
  const s = seeing(PUBLISHERS[3]!, { on: true, mode: 'view', link: 'live' });
  assert.equal(statusSentence(s).view.label, 'Not sharing');
  assert.equal(teamStatus(s)?.tone, 'success');
  assert.match(teamStatus(s)!.sentence, /Nothing of your game is sent/);
  assert.equal(indicatorView(s)?.label, 'Seeing your team, not sharing');
  // Sharing on, nothing chosen: still nothing is sent.
  assert.equal(indicatorView({ ...s, settings: { ...s.settings, enabled: true }, blocked_by: ['no_groups'] })?.label, 'Relay: not sharing');
  const both = seeing(PUBLISHERS[3]!, { on: true, mode: 'pub_recv', link: 'live' }, true);
  assert.equal(statusSentence(both).view.label, 'Sharing to alpha');
  assert.doesNotMatch(teamStatus(both)!.sentence, /Nothing/);
});

test('See my team has a sentence for every state, and names what is missing, not sharing', () => {
  assert.equal(teamStatus(off), null);
  for (const p of PUBLISHERS)
    for (const link of ['off', 'connecting', 'live', 'lost', 'unsupported'] as const) {
      const t = teamStatus(seeing(p, { on: true, mode: 'view', link }))!;
      assert.ok(t.label && t.sentence.endsWith('.'), `${p.state} ${link}`);
      if (['waiting', 'refused', 'unreachable', 'needs_sign_in', 'replaced'].includes(p.state)) assert.notEqual(t.tone, 'success', p.state);
    }
  const s = seeing({ state: 'off' }, { on: true, mode: 'off', link: 'off' });
  assert.equal(teamStatus({ ...s, blocked_by: ['not_live', 'relay_off', 'no_groups', 'signed_out'] })?.sentence, BLOCK_TEXT.signed_out);
  assert.equal(teamStatus({ ...s, blocked_by: ['not_live', 'no_groups'] })?.sentence, BLOCK_TEXT.not_live);
});

test('the reconnect question says only what was checked, and offers the right answers', () => {
  const ask = demoStatus(sharing, 'ask')!;
  assert.equal(ask.settings.enabled, false);
  assert.equal(ask.settings.team, false);
  const v = askView(ask.ask)!;
  assert.equal(v.title, 'Room \u201ctest125\u201d: reconnect?');
  assert.match(v.detail, /answers\. Whether the room is still open shows only once you join\./);
  assert.doesNotMatch(`${v.title} ${v.detail}`, /still open\.|is open|is up/);
  assert.deepEqual(v.actions, ['reconnect', 'not_now']);
  assert.deepEqual(askView(demoStatus(sharing, 'ask_checking')!.ask)!.actions, ['not_now']);
  const u = askView(demoStatus(sharing, 'ask_unreachable')!.ask)!;
  assert.equal(u.tone, 'warning');
  assert.match(u.title, /^Cannot reach /);
  assert.deepEqual(u.actions, ['try_again', 'not_now']);
  const c = askView(demoStatus(sharing, 'ask_closed')!.ask)!;
  assert.equal(c.title, 'Room \u201ctest125\u201d has closed.');
  assert.deepEqual(c.actions, ['dismiss']);
  assert.match(askView(demoStatus(sharing, 'ask_game_back')!.ask)!.title, /^The game is running again\. /);
  assert.equal(askView(null), null);
  assert.equal(askView(undefined), null);
  // One toast per question and check result; none while checking.
  assert.equal(askToastKey(demoStatus(sharing, 'ask_checking')!.ask), null);
  assert.equal(askToastKey(ask.ask), 'launch:test125:answers');
  assert.notEqual(askToastKey(ask.ask), askToastKey(demoStatus(sharing, 'ask_unreachable')!.ask));
});

test('a relay with room ids says what it found, and never makes joining another room the default', () => {
  const open = askView(demoStatus(sharing, 'room_open')!.ask)!;
  assert.equal(open.title, 'Room \u201ctest125\u201d is open, 3 online. Reconnect?');
  assert.deepEqual(open.actions, ['reconnect', 'not_now']);
  assert.equal(open.primary, 'reconnect');
  const other = askView(demoStatus(sharing, 'room_other')!.ask)!;
  assert.equal(other.title, 'A different room uses the name \u201ctest125\u201d now.');
  assert.match(other.detail, /Joining puts you in that other room/);
  assert.equal(other.primary, null);
  assert.equal(other.actions[0], 'not_now');
  assert.equal(other.labels.reconnect, 'Join the new room');
  const gone = askView(demoStatus(sharing, 'room_gone')!.ask)!;
  assert.equal(gone.title, 'Room \u201ctest125\u201d is closed, or you are no longer in it.');
  assert.deepEqual(gone.actions, ['dismiss']);
  assert.ok(!gone.actions.includes('reconnect'));
  // An older relay: today's wording, word for word.
  assert.deepEqual(askView(demoStatus(sharing, 'room_old')!.ask), askView(demoStatus(sharing, 'ask')!.ask));
  const refused = askView(demoStatus(sharing, 'room_refused')!.ask)!;
  assert.equal(refused.primary, null);
  assert.deepEqual(refused.actions, ['dismiss', 'reconnect']);
  assert.match(refused.detail, /did not let you back in/);
  const a = demoStatus(sharing, 'ask')!.ask!;
  const signIn = askView({ ...a, check: 'sign_in' })!;
  assert.equal(signIn.title, 'Room \u201ctest125\u201d: sign in again to check.');
  assert.ok(!signIn.actions.includes('reconnect'));
  const busy = askView({ ...a, check: 'unreachable', reason: 'the relay asks to wait before it is asked again', retry_in_s: 30 })!;
  assert.match(busy.detail, /try again in 30 s\./);
  assert.deepEqual(busy.actions, ['try_again', 'not_now']);
});

test('Reconnect names what comes back on', () => {
  const a = demoStatus(sharing, 'ask')!.ask!;
  assert.match(askView(a)!.detail, /Reconnect turns on sharing and See my team, with the same kinds of data\./);
  assert.match(askView({ ...a, team: false })!.detail, /Reconnect turns on sharing, with the same kinds of data\./);
  assert.match(askView({ ...a, share: false })!.detail, /Reconnect turns on See my team\./);
  assert.match(askView({ ...a, signed_in: false })!.detail, /Sign in again first/);
});

test('the game-closed clock reads in whole minutes, rounded up', () => {
  assert.deepEqual(leaveView({ state: 'counting', left_s: 400, after_min: 10 }), { tone: 'warning', label: 'Game closed', sentence: 'Game closed. Leaving the room in 7 min.', stay: true });
  assert.equal(leaveView({ state: 'counting', left_s: 600, after_min: 10 })!.sentence, 'Game closed. Leaving the room in 10 min.');
  assert.equal(leaveView({ state: 'counting', left_s: 1, after_min: 5 })!.sentence, 'Game closed. Leaving the room in 1 min.');
  assert.equal(minutesLeft(0), 1);
  assert.equal(leaveView({ state: 'stayed' })!.stay, false);
  assert.equal(leaveView({ state: 'left', after_min: 10 })!.sentence, 'Left the room: the game was closed for 10 minutes.');
  assert.equal(leaveView(null), null);
});

test('the leave choices: 5, 10, 15 minutes or never, and a hand-edited value as its own', () => {
  assert.deepEqual(
    leaveOptions(10).map((o) => o.id),
    ['5', '10', '15', 'never'],
  );
  assert.deepEqual(
    leaveOptions(null).map((o) => o.id),
    ['5', '10', '15', 'never'],
  );
  assert.deepEqual(
    leaveOptions(7).map((o) => o.label),
    ['5 minutes', '7 minutes', '10 minutes', '15 minutes', 'Never'],
  );
  assert.deepEqual(
    ON_START_OPTIONS.map((o) => o.label),
    ['Ask before reconnecting to the last room', 'Reconnect by myself'],
  );
});
