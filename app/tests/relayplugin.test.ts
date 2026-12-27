// The telemetry relay's row in the Plugins list: its buttons and words in every state, the
// question before sharing starts, where the setup opens, and the browser mock's one switch.
// Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { firstNeeded, partSummary, rowActions, rowNote, sentText, signInText, startConfirm } from '../src/lib/relayplugin.ts';
import { closeText, firstMissingStep, missingFor, initialDraft, nextStep, sendsText, stepDone } from '../src/lib/relaywizard.ts';
import { JoinQueue, relayOn, wasOnText } from '../src/lib/relay.ts';
import { DEMO_JOIN_LINK, RELAY_DEMO_STATES, createRelayMock, demoStatus } from '../src/lib/contract/mock-relay.ts';
import { createPluginsMock, relayRowState } from '../src/lib/contract/mock-plugins.ts';
import { RELAY_PLUGIN, chipOf, grantText, stateLine } from '../src/lib/plugins.ts';
import type { RelayStatus } from '../src/lib/contract/relay.ts';
import type { PluginList } from '../src/lib/contract/plugins.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const demo = (s: string): RelayStatus => demoStatus(samples.relay_status_sharing, s)!;
const fresh: RelayStatus = samples.relay_status;

test('every state has a next step, and Stop whenever sharing is on', () => {
  const first: Record<string, string> = {
    sharing: 'stop',
    connecting: 'stop',
    waiting: 'stop',
    needs_sign_in: 'sign_in',
    replaced: 'retry',
    refused: 'check_room',
    unreachable: 'retry',
    signing_in: 'cancel_sign_in',
    blocked: 'set_up',
    other_relay: 'sign_in',
    ready: 'start',
    signed_out: 'sign_in',
    sign_in_refused: 'sign_in',
    waiting_game: 'stop',
    was_on: 'start',
    ask: 'start',
    ask_checking: 'start',
    ask_unreachable: 'start',
    ask_closed: 'check_room',
    ask_game_back: 'start',
    room_open: 'start',
    room_other: 'start',
    room_gone: 'start',
    room_old: 'start',
    room_refused: 'check_room',
    counting: 'stop',
    stayed: 'stop',
    left: 'start',
  };
  assert.deepEqual(Object.keys(first).sort(), [...RELAY_DEMO_STATES].sort());
  for (const [state, action] of Object.entries(first)) {
    const s = demo(state);
    const a = rowActions(s, s.sign_in.in_progress);
    assert.equal(a[0], action, state);
    assert.equal(a.includes('stop'), s.settings.enabled, state);
    assert.ok(!(a.includes('start') && a.includes('stop')), state);
    assert.equal(a.includes('sign_out'), s.sign_in.signed_in, state);
  }
  assert.deepEqual(rowActions(fresh, false), ['set_up']);
});

test('sharing left on before the update is asked about, not started', () => {
  const s = demo('was_on');
  assert.equal(wasOnText(s), `Sharing with ${s.host} was on before the update. Start it again?`);
  assert.equal(wasOnText(demo('ready')), null);
  assert.equal(wasOnText({ ...s, settings: { ...s.settings, enabled: true } }), null);
  assert.equal(wasOnText(null), null);
});

test('a second join link never replaces the one being read', () => {
  const shown: (string | null)[] = [];
  let run: (() => void) | null = null;
  const q = new JoinQueue<string>((j) => shown.push(j), (f) => (run = f));
  q.offer('first');
  q.offer('second');
  q.offer('third');
  assert.deepEqual(shown, ['first']);
  assert.ok(q.waiting);
  q.done();
  // Closed first: a second click on the same spot meets no dialog.
  assert.deepEqual(shown, ['first', null]);
  q.offer('fourth');
  run!();
  assert.deepEqual(shown, ['first', null, 'fourth']);
  q.done();
  q.done();
  assert.deepEqual(shown, ['first', null, 'fourth', null]);
  assert.ok(!q.waiting);
  // The store shows links through it only.
  const store = readFileSync(new URL('../src/lib/stores/relay.svelte.ts', import.meta.url), 'utf8');
  assert.equal(store.match(/this\.join = /g)?.length, 1);
});

test('nothing is sent until started, and the question names the relay, the data and the readers', () => {
  assert.match(rowNote(demo('ready'), false)!, /Nothing is sent until you start/);
  assert.match(rowNote(fresh, false)!, /Still needed: relay address/);
  assert.equal(sentText(fresh), null);
  const c = startConfirm(demo('ready'));
  const text = [c.title, ...c.lines].join(' ');
  assert.ok(text.includes(demo('ready').host!) && text.includes(sentText(demo('ready'))!));
  assert.match(text, /operator and everyone in the room can read/);
  assert.match(text, /Discord user id/);
});

test('an ended sign-in asks for a new one everywhere', () => {
  const s = demo('needs_sign_in');
  assert.match(signInText(s, false), /ended/);
  assert.equal(stepDone('sign_in', s), false);
  assert.equal(nextStep('room', s), 'sign_in');
  assert.equal(firstMissingStep(s), 'sign_in');
  assert.match(missingFor('sign_in', s, initialDraft(s))!, /Sign in again/);
});

test('the setup opens at the first missing step and says when anything is sent', () => {
  assert.equal(firstMissingStep(null), 'relay');
  assert.equal(firstMissingStep(fresh), 'relay');
  assert.equal(firstMissingStep(demo('blocked')), 'room');
  assert.equal(firstMissingStep(demo('signed_out')), 'sign_in');
  assert.equal(firstMissingStep(demo('ready')), 'review');
  assert.match(sendsText(false), /Nothing is sent until/);
  assert.match(sendsText(true), /Sharing is on/);
  assert.match(closeText(false, true), /turned off/);
});

test('the row state follows the relay; errors read as errors', () => {
  const list: PluginList = samples.plugins_list;
  const row = list.plugins.find((p) => p.id === RELAY_PLUGIN)!;
  const chip = (s: string) => chipOf({ ...row, enabled: true, state: relayRowState(demo(s)) }).label;
  assert.equal(chip('sharing'), 'On');
  for (const s of ['refused', 'replaced', 'unreachable']) assert.equal(chip(s), 'Error', s);
  for (const s of ['connecting', 'waiting', 'needs_sign_in', 'blocked', 'waiting_game']) assert.equal(chip(s), 'Waiting', s);
  // The relay's own words are not in the plugin row.
  assert.ok(!JSON.stringify(relayRowState(demo('refused'))).includes('wrong room password'));
  assert.match(rowNote(demo('refused'), false)!, /wrong room password/);
  assert.equal(stateLine({ ...row, state: { state: 'off' } }, list).text, null);
  assert.match(grantText({ capability: 'trusted', scope: 'net-user-address' } as never), /address you enter/);
});

test('mock: the plugin switch shows or hides the relay and never starts sharing', async () => {
  const relay = createRelayMock(
    { status: samples.relay_status, sharing: samples.relay_status_sharing, demo: 'sharing' },
    { fail: (c, m) => { throw new Error(`${c}: ${m}`); }, log: () => {}, telemetryOn: () => true, changed: () => plugins.changed() },
  );
  const status = () => relay.handlers.relay_status({}) as RelayStatus;
  const plugins = createPluginsMock(samples.plugins_list, undefined, { relay: status, setRelayPlugin: (on) => relay.setPlugin(on), telemetryRuns: true });
  let seen: PluginList | null = null;
  plugins.onChange((l) => (seen = l));
  const row = (l: PluginList = plugins.handlers.plugins_list()) => l.plugins.find((p) => p.id === RELAY_PLUGIN)!;
  const set = (on: boolean) => plugins.handlers.plugin_set_enabled({ req: { id: RELAY_PLUGIN, enabled: on, confirm: false } }).outcome;
  assert.ok(row().enabled && status().settings.enabled);
  assert.equal(set(false), 'done');
  assert.ok(!row(seen!).enabled && !status().plugin && !status().settings.enabled && status().groups.length === 0);
  assert.throws(() => relay.handlers.relay_sign_in({}), /is off/);
  assert.equal(set(true), 'done');
  assert.ok(status().plugin && status().sign_in.signed_in && status().door && !status().settings.enabled);
  assert.equal(row().activity, 'Not sharing. Nothing is sent');
  await relay.handlers.set_relay_settings({ req: { settings: { ...status().settings, enabled: true }, password: null } });
  await relay.handlers.set_relay_settings({ req: { settings: { ...status().settings, address: 'wss://other.example.net' }, password: null } });
  assert.ok(!status().settings.enabled && !status().sign_in.signed_in && status().door === null && row().enabled);
  // A join link says it turns the plugin on, and starts nothing.
  set(false);
  const link = { req: { link: DEMO_JOIN_LINK } };
  assert.equal((await relay.handlers.relay_parse_link(link)).join!.turns_plugin_on, true);
  await relay.handlers.relay_accept_join(link);
  assert.ok(status().plugin && !status().settings.enabled);
});

test('the parts of the page: one line each, the first that needs something', () => {
  assert.equal(firstNeeded(fresh), 'join');
  assert.equal(firstNeeded(demo('blocked')), 'join');
  assert.equal(firstNeeded(demo('signed_out')), 'sign_in');
  assert.equal(firstNeeded(demo('needs_sign_in')), 'sign_in');
  assert.equal(firstNeeded(demo('ready')), null);
  assert.deepEqual(partSummary(demo('ready'), false), { join: 'relay.example.org, room alpha', sign_in: 'Signed in as Test Pilot', data: 'Ship, Location' });
  assert.deepEqual(partSummary(fresh, false), { join: 'No relay address yet', sign_in: 'Not signed in', data: 'Nothing chosen yet' });
  assert.match(partSummary(demo('blocked'), false).join, /no password or invite yet/);
});

test('no relay part shows while its plugin is off', () => {
  const off = samples.relay_status_plugin_off as RelayStatus;
  assert.equal(relayOn(off), false);
  assert.equal(relayOn(demo('ready')), true);
  assert.equal(relayOn(null), false);
  assert.equal(relayOn({ ...demo('ready'), available: false }), false);
  // Every relay part in the window asks for it. (The Settings tree lists the plugin itself, off or on.)
  const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  for (const f of ['components/screens/TelemetryScreen.svelte', 'components/telemetry/RelayIndicator.svelte', 'components/settings/SettingsSearchResults.svelte']) {
    assert.match(src(f), /relay\.on\b/, f);
    assert.doesNotMatch(src(f), /relay\.available/, f);
  }
  assert.match(src('components/telemetry/RelayPanel.svelte'), /<PluginOff plugin=\{RELAY_PLUGIN\}/);
});
