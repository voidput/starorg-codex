// The Relay settings drawer's logic (src/lib/relay.ts): "Still needed" words, the three steps
// and when the drawer docks beside the page. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DRAWER_DOCK_MIN, drawerMode, needsText, relaySteps, setupNeeds } from '../src/lib/relay.ts';

test('setupNeeds keeps only what the user fills in, in backend order', () => {
  assert.deepEqual(setupNeeds(['telemetry_off', 'not_live', 'relay_off', 'no_address', 'no_room', 'signed_out', 'no_groups']), ['no_address', 'no_room', 'signed_out', 'no_groups']);
  assert.deepEqual(setupNeeds(null), []);
});

test('needsText', () => {
  assert.equal(needsText(['relay_off', 'no_address', 'no_room', 'no_door', 'signed_out', 'no_groups']), 'Still needed: relay address, room, room password or invite, sign-in, at least one kind of data.');
  assert.equal(needsText(['relay_off', 'not_live']), null);
  assert.equal(needsText([]), null);
  assert.equal(needsText(undefined), null);
});

const groups = (sends: boolean) => [{ group: 'ship', on: sends, sends, sends_data: true, requires: null, fields: [] }];

test('relaySteps', () => {
  assert.deepEqual(relaySteps(null), { join: false, signIn: false, data: false });
  const s = { origin: 'wss://relay.example.org', settings: { room: 'alpha' }, door: 'invite', sign_in: { signed_in: true }, groups: groups(true) } as never;
  assert.deepEqual(relaySteps(s), { join: true, signIn: true, data: true });
  const t = { origin: null, settings: { room: 'alpha' }, door: null, sign_in: { signed_in: false }, groups: groups(false) } as never;
  assert.deepEqual(relaySteps(t), { join: false, signIn: false, data: false });
  const u = { origin: 'wss://relay.example.org', settings: { room: '' }, door: 'password', sign_in: { signed_in: false }, groups: null } as never;
  assert.equal(relaySteps(u).join, false);
  assert.equal(relaySteps(u).data, false);
});

test('drawerMode docks only in a wide area', () => {
  assert.equal(drawerMode(DRAWER_DOCK_MIN), 'dock');
  assert.equal(drawerMode(1400), 'dock');
  assert.equal(drawerMode(DRAWER_DOCK_MIN - 1), 'overlay');
  assert.equal(drawerMode(700), 'overlay');
});
