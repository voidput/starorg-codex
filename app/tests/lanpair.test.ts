// LAN view's "Pair a device" drawer and the privacy lines while LAN view listens
// (src/lib/lanView.ts, src/lib/telemetry.ts liveNote, mock-lan.ts `&lan=disabled`), and source
// checks that the drawer and the developer card share one pairing panel and one LAN state.
// Synthetic values only (the Rust samples' fake URL). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lanSharing, lanStateText, pairedText, pairTimeLeft } from '../src/lib/lanView.ts';
import { GAMELOG_LAN, GAMELOG_LOCAL, TELEMETRY_LAN, TELEMETRY_LOCAL, gamelogNote, liveNote } from '../src/lib/telemetry.ts';
import { createLanMock, lanMockFor } from '../src/lib/contract/mock-lan.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const fail = (code: string, message: string): never => {
  throw new Error(`${code}: ${message}`);
};
const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');

test('LAN view shares only while it listens in a build that has it', () => {
  assert.equal(lanSharing(samples.lan_status), true);
  assert.equal(lanSharing({ available: true, state: 'waiting_for_telemetry' }), false);
  assert.equal(lanSharing({ available: true, state: 'off' }), false);
  assert.equal(lanSharing(samples.lan_status_unavailable), false);
  assert.equal(lanSharing({ available: false, state: 'listening' }), false);
  assert.equal(lanSharing(null), false);
});

test('the privacy note never says "nothing leaves" of data a paired device sees', () => {
  assert.equal(liveNote('local', null, false), TELEMETRY_LOCAL);
  assert.equal(liveNote('local', null, true), TELEMETRY_LAN);
  for (const relay of ['local', 'sharing', 'nothing_chosen'] as const) {
    const on = liveNote(relay, 'relay.example', true);
    assert.match(on, /LAN view is on: paired devices on your network can view the live data/, relay);
    assert.ok(!/Nothing leaves this PC|so nothing leaves/.test(on), `${relay}: ${on}`);
    assert.match(on, /nothing else leaves this PC/i, relay);
    assert.ok(!liveNote(relay, 'relay.example', false).includes('LAN view'), relay);
  }
  assert.match(liveNote('sharing', 'relay.example', false), /go to relay\.example, and nothing else leaves this PC\.$/);
  assert.match(liveNote('sharing', null, false), /go to your relay,/);
  assert.match(liveNote('nothing_chosen', null, false), /no kind of data is chosen yet, so nothing leaves this PC\.$/);
  assert.equal(gamelogNote(false), GAMELOG_LOCAL);
  assert.equal(gamelogNote(true), GAMELOG_LAN);
  assert.ok(!GAMELOG_LAN.includes('Nothing leaves'));
});

test('the countdown, the paired count and the not-listening reasons', () => {
  assert.equal(pairTimeLeft(120_000, 0), '2:00');
  assert.equal(pairTimeLeft(61_500, 0), '1:02');
  assert.equal(pairTimeLeft(9_000, 0), '0:09');
  assert.equal(pairTimeLeft(1_000, 1_000), null);
  assert.equal(pairTimeLeft(0, 5_000), null);
  assert.equal(pairedText([]), 'No device paired yet');
  assert.equal(pairedText(null), 'No device paired yet');
  assert.equal(pairedText([{ connected: true }]), '1 paired device (1 connected)');
  assert.equal(pairedText([{ connected: false }, { connected: false }, { connected: true }]), '3 paired devices (1 connected)');
  assert.equal(pairedText([{ connected: false }, { connected: false }]), '2 paired devices');
  const base = { settings: { enabled: true, bind: null, port: 8766 }, telemetry_on: false };
  assert.equal(lanStateText({ ...base, state: 'port_in_use' }), 'Port 8766 is in use by another program.');
  assert.equal(lanStateText({ ...base, state: 'waiting_for_telemetry' }), 'LAN view starts once Live telemetry is on.');
  for (const state of ['off', 'waiting_for_telemetry', 'no_address', 'listening', 'port_in_use', 'address_gone', 'failed'] as const) assert.ok(lanStateText({ ...base, state }).length > 0, state);
});

test('the mock: LAN view off, turned on, then a pairing window with its code and time left', () => {
  const { sample, demo } = lanMockFor('disabled', samples);
  const h = createLanMock(sample, fail, demo).handlers;
  const off = h.lan_status();
  assert.equal(off.available, true);
  assert.equal(off.settings.enabled, false);
  assert.equal(off.state, 'off');
  assert.equal(off.pairing, null);
  assert.equal(lanSharing(off), false);
  assert.equal(h.lan_pair_qr(), null);
  const on = h.lan_configure({ req: { settings: { ...off.settings, enabled: true } } });
  assert.equal(on.state, 'listening');
  assert.equal(on.pairing, null);
  const open = h.lan_pair_begin();
  assert.equal(open.pairing?.code, samples.lan_status.pairing.code);
  assert.equal(open.settings.enabled, true);
  assert.ok(pairTimeLeft(open.pairing!.expires_ms, Date.now()), 'the demo window is open now');
  assert.deepEqual(h.lan_pair_qr(), samples.lan_pair_qr);
  assert.equal(h.lan_configure({ req: { settings: { ...open.settings, enabled: false } } }).state, 'off');
});

test('one pairing panel and one LAN state behind the card and the drawer', () => {
  const panel = src('components/settings/PairingPanel.svelte');
  const card = src('components/settings/LanDevSection.svelte');
  const drawer = src('components/telemetry/PairDrawer.svelte');
  for (const [name, s] of [['LanDevSection', card], ['PairDrawer', drawer]] as const) {
    assert.match(s, /<PairingPanel\b/, name);
    assert.ok(!s.includes('lanApi.'), `${name} goes through the shared store`);
    assert.ok(!s.includes('pairQr'), `${name} keeps no QR copy`);
  }
  assert.ok(!panel.includes('lanApi.'), 'the panel goes through the shared store');
  assert.match(drawer, /<SideDrawer\b/);
  assert.match(drawer, /Turn on LAN view/);
  assert.match(drawer, /settingsSection = 'lan-view'/);
  const live = src('components/screens/TelemetryScreen.svelte');
  const sharing = src('components/screens/SharingScreen.svelte');
  for (const [name, s] of [['TelemetryScreen', live], ['SharingScreen', sharing]] as const) {
    assert.match(s, /\{#if lan\.available\}<PairButton|\{#if lan\.available\}\s*<div[^]*?<PairButton/, `${name}: the button only with LAN view`);
    assert.match(s, /\{#if lan\.available\}\s*<PairDrawer/, `${name}: the drawer only with LAN view`);
  }
  assert.ok(!live.includes('{TELEMETRY_LOCAL}'), 'the Live note goes through liveNote');
  assert.match(live, /liveNote\(sharingNote\(relay\.status\), relay\.status\?\.host \?\? null, lan\.sharing\)/);
  // One drawer at a time on the Live page: each one's opening closes the other two.
  assert.match(live, /if \(telePanels\.pairOpen\) untrack\(\(\) => \(\(relay\.panelOpen = false\), \(telePanels\.quickOpen = false\)\)\)/);
  assert.match(live, /if \(relay\.panelOpen\) untrack\(\(\) => \(\(telePanels\.quickOpen = false\), \(telePanels\.pairOpen = false\)\)\)/);
  assert.match(live, /if \(telePanels\.quickOpen\) untrack\(\(\) => \(\(relay\.panelOpen = false\), \(telePanels\.pairOpen = false\)\)\)/);
});

test('every Game.log line of what a device is served follows LAN view; People keep "nothing leaves"', () => {
  const events = src('components/telemetry/EventsPanel.svelte');
  assert.ok(!events.includes('{GAMELOG_LOCAL}'), 'Events: devices get the Game.log events');
  assert.match(events, /\{gamelogNote\(lan\.sharing\)\}/);
  const section = src('components/settings/TelemetrySection.svelte');
  const read = section.slice(section.indexOf('Read only, nothing is written.'));
  assert.match(read, /^Read only, nothing is written\. \{gamelogNote\(lan\.sharing\)\}/, '"Read Game.log events" details');
  // People are withheld from devices (lan/project.rs remote_gamelog): their line stays local.
  assert.match(src('components/telemetry/PeoplePanel.svelte'), /\{GAMELOG_LOCAL\}/);
  assert.match(section, /never looked up online\. \{GAMELOG_LOCAL\}/);
});

test('leaving the page with the Pair drawer open closes it and the pairing window', () => {
  const drawer = src('components/telemetry/PairDrawer.svelte');
  const destroy = drawer.slice(drawer.indexOf('onDestroy(() => {'));
  assert.ok(destroy.length > 0 && drawer.includes('onDestroy(() => {'), 'an unmount cleanup');
  assert.match(destroy, /^onDestroy\(\(\) => \{\s*if \(!telePanels\.pairOpen\) return;\s*telePanels\.pairOpen = false;[^]*?lan\.cancelPairing\(\)/);
});

test('on Sharing the shared LAN error shows once: in the drawer while it is open', () => {
  const card = src('components/settings/LanDevSection.svelte');
  assert.match(card, /\{#if lan\.error && pairingHere\}<p[^>]*role="alert"/);
  assert.match(card, /const pairingHere = \$derived\(!\(drawer && telePanels\.pairOpen\)\);/);
  assert.match(src('components/telemetry/PairDrawer.svelte'), /\{#if lan\.error\}<p[^>]*role="alert"/);
});
