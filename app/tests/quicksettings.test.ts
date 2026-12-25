// The Live telemetry page's Telemetry settings drawer (docs/plans/specs/settings-tree.md, part B):
// its LAN view and stream overlay status lines, and the rules its source keeps (shared stores,
// groups only in a build with them, one drawer at a time, no mode or channel).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { lanStatusLine } from '../src/lib/lanView.ts';
import { overlayStatusLine } from '../src/lib/overlayCard.ts';
import type { LanState } from '../src/lib/contract/lan.ts';

const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');

const lanAt = (state: LanState, enabled = true, address: string | null = '192.168.1.20') => ({
  state,
  settings: { enabled, bind: null, port: 8766 },
  telemetry_on: true,
  address,
});

test('LAN view in one line: off, listening at its address, waiting, or why not', () => {
  assert.deepEqual(lanStatusLine(lanAt('off', false)), { tone: 'muted', label: 'Off', text: 'Nothing is served on your network.' });
  // Switched off but the server still reports its last state: the switch wins.
  assert.equal(lanStatusLine(lanAt('listening', false)).label, 'Off');
  assert.deepEqual(lanStatusLine(lanAt('listening')), { tone: 'success', label: 'Listening', text: 'Listening at 192.168.1.20:8766.' });
  assert.equal(lanStatusLine(lanAt('listening', true, null)).text, 'Listening.');
  const waiting = lanStatusLine(lanAt('waiting_for_telemetry'));
  assert.equal(waiting.tone, 'info', 'waiting for Live telemetry is not a problem');
  assert.match(waiting.text, /Live telemetry/);
  for (const st of ['no_address', 'port_in_use', 'address_gone', 'failed'] as const) {
    const l = lanStatusLine(lanAt(st));
    assert.equal(l.tone, 'warning', st);
    assert.equal(l.label, 'Not listening', st);
    assert.ok(l.text.length > 0, st);
  }
  assert.match(lanStatusLine(lanAt('port_in_use')).text, /8766/);
});

test('stream overlay in one line: where it listens and whether an OBS page is open', () => {
  const o = { state: 'listening' as const, port: 8768, no_channel: false, streams: 2, error: null };
  assert.deepEqual(overlayStatusLine(o), { tone: 'success', label: 'Listening', text: 'On 127.0.0.1:8768; 2 OBS pages connected.' });
  assert.equal(overlayStatusLine({ ...o, streams: 1 }).text, 'On 127.0.0.1:8768; 1 OBS page connected.');
  assert.deepEqual(overlayStatusLine({ ...o, streams: 0 }), { tone: 'info', label: 'Listening', text: 'On 127.0.0.1:8768; no OBS page is open.' });
  assert.equal(overlayStatusLine({ ...o, no_channel: true }).tone, 'warning');
  assert.deepEqual(overlayStatusLine({ ...o, state: 'off', streams: 0 }), { tone: 'muted', label: 'Off', text: 'Nothing is served.' });
  assert.equal(overlayStatusLine({ ...o, state: 'waiting_for_telemetry' }).label, 'Waiting for Live telemetry');
  assert.equal(overlayStatusLine({ ...o, state: 'port_in_use', error: null }).text, 'Port 8768 is in use by another program.');
  assert.equal(overlayStatusLine({ ...o, state: 'failed', error: 'Could not bind.' }).text, 'Could not bind.');
});

test('the drawer: shared stores only, LAN view and the overlay only in a build with them, no mode or channel', () => {
  const panel = src('components/telemetry/QuickSettingsPanel.svelte');
  // Groups hidden without the feature.
  assert.match(panel, /\{#if lan\.available && lst\}/);
  assert.match(panel, /\{#if ost\?\.available\}/);
  // The same stores and calls as the cards (nothing is called directly).
  for (const api of ['lanApi.', 'overlayApi.', 'telemetryApi.', 'navigator.clipboard']) assert.ok(!panel.includes(api), `${api} goes through a store`);
  assert.match(panel, /lan\.configure\(\{ \.\.\.lst\.settings, enabled: on \}\)/);
  assert.match(panel, /overlay\.configure\(on, ost\.port\)/);
  assert.match(panel, /overlay\.copy\(view\.url\)/);
  assert.match(panel, /<DisplayButton /);
  assert.match(panel, /autoOpenSetting\.set\('open', on\)/);
  assert.match(panel, /<DisplayModeSetting label=\{modeSlot === 1 \? 'Window mode' : .*\} stack slot=\{modeSlot\} \/>/);
  // "Pair a device" opens the page's pairing drawer; the page then closes this one.
  assert.match(panel, /function pairDevice\(\) \{\s*telePanels\.pairOpen = true;/);
  assert.match(src('components/screens/TelemetryScreen.svelte'), /if \(telePanels\.pairOpen\) untrack\(\(\) => \(\(relay\.panelOpen = false\), \(telePanels\.quickOpen = false\)\)\)/);
  // Links to the full cards in Settings.
  assert.match(panel, /openSettings\('lan-view'\)/);
  assert.match(panel, /app\.go\('share-overlay'\)/);
  // Never the mode or the channel: they rewrite USER.cfg and ask first.
  assert.ok(!panel.includes('TelemetrySection'));
  assert.ok(!/\btelemetry\.(save|configure|setMode|setChannel)/.test(panel), 'no Live telemetry mode or channel change');
  // Every control has a name: each switch a label, the select a label element and aria-label.
  assert.match(panel, /<label for="\{uid\}-overlay-view"/);
  assert.match(panel, /ariaLabel="Overlay to copy"/);
});

test('the overlay card copies through the same store call as the drawer', () => {
  const card = src('components/settings/OverlaySection.svelte');
  assert.ok(!card.includes('navigator.clipboard'), 'one copy path');
  assert.match(card, /overlay\.copy\(text\)/);
  assert.match(card, /<Card\.Root id="stream-overlay"/);
  assert.match(src('components/settings/LanSection.svelte'), /<Card\.Root id="lan-view"/);
  const settings = src('components/settings/TelemetryCategory.svelte');
  assert.ok(settings.includes('<LanSection />') && !settings.includes('OverlaySection'), 'Settings has LAN view; the overlay has its own page');
});
