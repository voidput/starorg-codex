// LAN view's "Pair a device" drawer and the privacy lines while LAN view listens
// (src/lib/lanView.ts, src/lib/telemetry.ts liveNote, mock-lan.ts `&lan=disabled`), and source
// checks that the drawer and the LAN view card share one pairing panel and one LAN state.
// Synthetic values only (the Rust samples' fake URL). Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { agoText, deviceLine, deviceState, lanSharing, lanStateText, newCodeBlocked, pairEndedShown, pairEndedText, pairedText, pairTimeLeft } from '../src/lib/lanView.ts';
import { GAMELOG_LAN, GAMELOG_LOCAL, TELEMETRY_LAN, TELEMETRY_LOCAL, gamelogNote, liveNote } from '../src/lib/telemetry.ts';
import { PENDING_MS, forgetPending, loadPending, loadSecret, savePending, saveSecret, type PendingPair } from '../src/lib/remote/protocol.ts';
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
  const card = src('components/settings/LanSection.svelte');
  const drawer = src('components/telemetry/PairDrawer.svelte');
  for (const [name, s] of [['LanSection', card], ['PairDrawer', drawer]] as const) {
    assert.match(s, /<PairingPanel\b/, name);
    assert.ok(!s.includes('lanApi.'), `${name} goes through the shared store`);
    assert.ok(!s.includes('pairQr'), `${name} keeps no QR copy`);
  }
  assert.ok(!panel.includes('lanApi.'), 'the panel goes through the shared store');
  assert.match(drawer, /<SideDrawer\b/);
  assert.match(drawer, /Turn on LAN view/);
  assert.match(drawer, /settingsSection = 'lan-view'/);
  const live = src('components/screens/TelemetryScreen.svelte');
  const sharing = src('components/screens/SharePage.svelte');
  assert.match(live, /\{#if lan\.available\}<PairButton/, 'Live: the button only with LAN view');
  assert.match(live, /\{#if lan\.available\}\s*<PairDrawer/, 'Live: the drawer only with LAN view');
  assert.match(sharing, /\{#if lan\.available\}\s*\{#if lan\.status\?\.settings\.enabled\}<div><PairButton/, 'Phone or tablet: the button while LAN view is on');
  assert.match(sharing, /\{#if lan\.available && screen === 'share-lan'\}\s*<PairDrawer/);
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
  const card = src('components/settings/LanSection.svelte');
  assert.match(card, /\{#if lan\.error && pairingHere\}<p[^>]*role="alert"/);
  assert.match(card, /const pairingHere = \$derived\(!\(drawer && telePanels\.pairOpen\)\);/);
  assert.match(src('components/telemetry/PairDrawer.svelte'), /\{#if lan\.error\}<p[^>]*role="alert"/);
});

test('New code: the PC says how the window ended, the countdown reaching 0 shows it too, a waiting device blocks it', () => {
  const win = { url: 'u', plain_url: 'p', code: '2345-6789', expires_ms: 1 };
  const req = { request: 'r', name: 'Phone', check: '0427', from: 'x' };
  assert.equal(pairEndedShown({ pairing: null, request: null, pair_ended: 'expired' }, false), 'expired');
  assert.equal(pairEndedShown({ pairing: null, request: null, pair_ended: 'locked' }, false), 'locked');
  assert.equal(pairEndedShown({ pairing: null, request: null, pair_ended: null }, false), null, 'cancelled, used or dismissed');
  assert.equal(pairEndedShown({ pairing: win, request: null, pair_ended: null }, false), null, 'open');
  assert.equal(pairEndedShown({ pairing: win, request: null, pair_ended: null }, true), 'expired', 'the panel counted down to 0 first');
  assert.equal(pairEndedShown({ pairing: null, request: req, pair_ended: 'expired' }, false), null, 'a device asks: its dialog');
  assert.equal(pairEndedShown(null, true), null);
  assert.match(pairEndedText('expired'), /^Code expired\./);
  assert.match(pairEndedText('locked'), /too many wrong codes/);
  assert.equal(newCodeBlocked({ request: req }), true);
  assert.equal(newCodeBlocked({ request: null }), false);
  assert.equal(newCodeBlocked(null), false);
});

test('the mock: New code gives a fresh window, refused while a device waits', () => {
  const m = createLanMock(samples.lan_status, fail, { status: samples.lan_status, qr: { svg: '<svg/>', expires_ms: 0 } } as never);
  const a = m.handlers.lan_pair_begin();
  assert.ok(a.pairing);
  if (a.request) {
    assert.throws(() => m.handlers.lan_pair_renew(), /accept or decline it first/);
    m.handlers.lan_pair_decide();
  }
  const b = m.handlers.lan_pair_renew();
  assert.ok(b.pairing && b.pairing.expires_ms >= a.pairing!.expires_ms);
  assert.equal(b.request, null);
});

test('the mock: a window runs out on the PC (pair_ended), Cancel, New code and LAN off clear it', async () => {
  const qr = { svg: '<svg/>', expires_ms: 0 };
  const { demo } = lanMockFor('expiring', { lan_status: samples.lan_status, lan_pair_qr: qr });
  const m = createLanMock(samples.lan_status, fail, demo);
  const a = m.handlers.lan_status();
  assert.ok(a.pairing && !a.request && a.pair_ended === null, 'open, nobody asking');
  await new Promise((r) => setTimeout(r, 3100));
  const b = m.handlers.lan_status();
  assert.equal(b.pairing, null);
  assert.equal(b.pair_ended, 'expired');
  assert.equal(m.handlers.lan_pair_cancel().pair_ended, null, 'Cancel (the drawer closing) dismisses it');
  const e = createLanMock(samples.lan_status, fail, lanMockFor('expired', { lan_status: samples.lan_status, lan_pair_qr: qr }).demo);
  assert.equal(e.handlers.lan_status().pair_ended, 'expired');
  const renewed = e.handlers.lan_pair_renew();
  assert.ok(renewed.pairing);
  assert.equal(renewed.pair_ended, null);
  assert.notEqual(e.handlers.lan_pair_renew().pairing!.code, renewed.pairing!.code, 'each window a code of its own');
  const off = createLanMock(samples.lan_status, fail, lanMockFor('expired', { lan_status: samples.lan_status, lan_pair_qr: qr }).demo);
  assert.equal(off.handlers.lan_configure({ req: { settings: { ...samples.lan_status.settings, enabled: false } } }).pair_ended, null, 'LAN view off');
});

test('the pairing panel: New code in both states, never disabled out of reach, its reason linked', () => {
  const panel = src('components/settings/PairingPanel.svelte');
  assert.match(panel, /aria-disabled=\{blocked\} aria-describedby=\{blocked \? hintId : undefined\}/);
  assert.doesNotMatch(panel, /disabled=\{blocked\}(?! aria)/, 'no native disabled: it stays focusable');
  assert.match(panel, /function renew\(\) \{\s*if \(!newCodeBlocked\(lan\.status\)\)/, 'the click is guarded');
  assert.equal((panel.match(/\{@render newCode\(/g) ?? []).length, 2, 'open window and ended');
  assert.equal((panel.match(/\{@render waitHint\(\)\}/g) ?? []).length, 2, 'the reason in both');
  assert.match(panel, /<p role="status">\{pairEndedText\(ended\)\}<\/p>/);
  const drawer = src('components/telemetry/PairDrawer.svelte');
  assert.match(drawer, /!s\.pairing && !s\.request && !s\.pair_ended/, 'no second "Show a pairing code" under Code expired');
  assert.equal((drawer.match(/st\?\.pairing \|\| st\?\.request \|\| st\?\.pair_ended\) void lan\.cancelPairing\(\)/g) ?? []).length, 2, 'closing the drawer dismisses it');
  const store = src('lib/stores/lan.svelte.ts');
  assert.match(store, /renewPairing\(\) \{[^}]*lanApi\.pairRenew\(\)/);
});

test('a device paired on the PC that never made a signed request shows as never connected', () => {
  assert.equal(deviceState({ connected: true, last_seen_ms: 1 }), 'connected');
  assert.equal(deviceState({ connected: false, last_seen_ms: null }), 'never');
  assert.equal(deviceState({ connected: false, last_seen_ms: 1_700_000_000_000 }), null);
  assert.match(src('components/settings/LanDeviceList.svelte'), /deviceState\(d\) === 'never'\}<span[^>]*>never connected<\/span>/);
});

test('a paired device line: online or last seen, and when and how it paired', () => {
  const now = 10 * 86_400_000;
  assert.equal(agoText(now - 5_000, now), 'just now');
  assert.equal(agoText(now - 5 * 60_000, now), '5 min ago');
  assert.equal(agoText(now - 3 * 3_600_000, now), '3 h ago');
  assert.equal(agoText(now - 86_400_000, now), '1 day ago');
  assert.equal(agoText(Date.UTC(2023, 10, 14, 12), Date.UTC(2026, 11, 21)), 'on 14 Nov 2023');
  assert.equal(deviceLine({ connected: true, last_seen_ms: now, added_ms: now - 2 * 86_400_000, paired_by: 'qr' }, now), 'Paired 2 days ago by QR code', 'online is said once, by the badge beside the name');
  assert.equal(deviceLine({ connected: false, last_seen_ms: null, added_ms: now, paired_by: 'code' }, now), 'Paired just now by code', 'never connected is said once, beside the name');
  assert.equal(deviceLine({ connected: false, last_seen_ms: now - 120_000, added_ms: now, paired_by: 'qr' }, now), 'Last seen 2 min ago · paired just now by QR code');
});

test('the mock demo changes its device list as the PC would', () => {
  const { sample, demo } = lanMockFor('pairing', samples);
  const h = createLanMock(sample, fail, demo).handlers as unknown as Record<string, (a?: unknown) => { devices: { id: string; name: string; allow_actions: boolean; screen: string | null }[] }>;
  const first = h.lan_status().devices;
  assert.equal(first.length, 2);
  const id = first[0].id;
  assert.equal(h.lan_device_update({ req: { id, name: 'Kitchen tablet', allow_actions: null } }).devices[0].name, 'Kitchen tablet');
  assert.equal(h.lan_device_update({ req: { id, name: null, allow_actions: true } }).devices[0].allow_actions, true);
  assert.equal(h.lan_device_screen({ req: { id, screen: 'mine' } }).devices[0].screen, 'mine');
  assert.equal(h.lan_device_screen({ req: { id, screen: null } }).devices[0].screen, null);
  assert.throws(() => h.lan_device_screen({ req: { id: first[1].id, screen: 'mine' } }), /Turn on Screens/, 'its screens are off');
  assert.equal(h.lan_device_remove({ req: { id } }).devices.length, 1);
  assert.equal(h.lan_devices_clear().devices.length, 0);
});

test('a Remove that could not be saved shows beside the device list in every layout, worded as the app says', () => {
  const section = readFileSync(new URL('../src/components/settings/LanSection.svelte', import.meta.url), 'utf8');
  const line = section.split('\n').find((l) => l.includes('lan.removeError'))!;
  assert.ok(line, 'the card shows lan.removeError');
  assert.ok(!/pairingHere|devices\.length/.test(line), 'not only while pairing shows here, and with no device left too');
  const store = readFileSync(new URL('../src/lib/stores/lan.svelte.ts', import.meta.url), 'utf8');
  assert.match(store, /this\.removeError = this\.error;\s*this\.error = null;\s*void this\.read\(\);/, 'one alert, and the list read again');
  const rs = readFileSync(new URL('../src-tauri/src/lan.rs', import.meta.url), 'utf8');
  assert.match(rs, /"Removed for now; the list could not be saved, so it returns after a restart\."/);
});

test('a started pairing and the scanned code outlive a refresh, for five minutes, in this tab only', () => {
  const m = new Map<string, string>();
  const tab = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
  const secret = 'AAAAAAAAAAAAAAAAAAAAAA';
  const p: PendingPair = { via: 'qr', code: secret, nonce: 'n', name: 'Phone', request: 'r', server_nonce: 's', at: 1000 };
  saveSecret(tab, secret, 1000);
  savePending(tab, p);
  assert.deepEqual(loadPending(tab, 2000), p);
  assert.equal(loadSecret(tab, 2000), secret);
  assert.equal(loadPending(tab, 1000 + PENDING_MS), null, 'too old');
  assert.equal(loadSecret(tab, 1000 + PENDING_MS), null);
  assert.equal(m.size, 0, 'and taken out');
  savePending(tab, p);
  saveSecret(tab, secret, 1000);
  forgetPending(tab);
  assert.equal(m.size, 0);
  tab.setItem('codex-lan-pairing', '{"at":1000,"via":"qr"}');
  assert.equal(loadPending(tab, 2000), null, 'junk');
  assert.equal(loadPending(null, 0), null);
});
