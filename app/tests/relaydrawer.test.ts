// The Relay settings drawer's logic (src/lib/relay.ts): "Still needed" words, the three steps
// and when the drawer docks beside the page. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { DRAWER_DOCK_MIN, drawerMode, keyringChecking, needsText, relaySteps, setupNeeds, signOutFailure } from '../src/lib/relay.ts';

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

test('relaySteps while the keyring is being read: neither done nor to do', () => {
  const checking = { origin: 'wss://relay.example.org', settings: { room: 'alpha' }, door: null, sign_in: { signed_in: false, checking: true }, groups: groups(true) } as never;
  assert.equal(keyringChecking(checking), true);
  assert.deepEqual(relaySteps(checking), { join: null, signIn: null, data: true });
  // What is known stays known: a door or a sign-in read before.
  const known = { origin: 'wss://relay.example.org', settings: { room: 'alpha' }, door: 'password', sign_in: { signed_in: true, checking: true }, groups: groups(false) } as never;
  assert.deepEqual(relaySteps(known), { join: true, signIn: true, data: false });
  // No room or address: step 1 is not done, whatever the keyring holds.
  const noRoom = { origin: 'wss://relay.example.org', settings: { room: '' }, door: null, sign_in: { signed_in: false, checking: true }, groups: null } as never;
  assert.equal(relaySteps(noRoom).join, false);
  assert.equal(relaySteps(noRoom).signIn, null);
  assert.equal(keyringChecking(null), false);
});

test('drawerMode docks only in a wide area', () => {
  assert.equal(drawerMode(DRAWER_DOCK_MIN), 'dock');
  assert.equal(drawerMode(1400), 'dock');
  assert.equal(drawerMode(DRAWER_DOCK_MIN - 1), 'overlay');
  assert.equal(drawerMode(700), 'overlay');
});

test('a Sign out answered with an error says it signed out and what is left', () => {
  const kept = signOutFailure({
    code: 'internal',
    message: 'Signed out and sharing stopped, but the relay sign-in could not be removed from the keyring or the app folder.',
  });
  assert.equal(kept.tone, 'warning');
  assert.equal(kept.title, 'Signed out, but the sign-in may still be on this computer');
  // A sign-out whose mark could not be saved: the title never claims where the sign-in is.
  const unmarked = signOutFailure({
    code: 'internal',
    message: 'Signed out and sharing stopped, and the relay sign-in was removed from the keyring and the app folder as far as this session can tell, but the sign-out could not be saved.',
  });
  assert.equal(unmarked.tone, 'warning');
  assert.doesNotMatch(unmarked.title, /keyring/);
  assert.doesNotMatch(kept.title, /not signed out/i);
  assert.match(kept.detail, /^Signed out and sharing stopped/);
  // Only a build without the relay is no sign-out.
  const off = signOutFailure({ code: 'not-implemented', message: 'Sharing with a relay is not available in this version.' });
  assert.equal(off.tone, 'error');
  assert.equal(off.title, 'Not signed out');
});
