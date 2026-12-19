// A build without the relay (RelayStatus.available false; the app's `relay` cargo feature, off
// in release builds for now): no relay control, sentence or search entry anywhere, and the
// browser mock's `?relay=unavailable` answers like the Rust host. Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { indicatorView, relayAvailable, relaySendsTo, sharingNote } from '../src/lib/relay.ts';
import { RELAY_NOT_AVAILABLE, createRelayMock } from '../src/lib/contract/mock-relay.ts';
import { searchSettings } from '../src/lib/settings.ts';
import type { RelayStatus } from '../src/lib/contract/relay.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const unavailable = samples.relay_status_unavailable as RelayStatus;
const sharing = samples.relay_status_sharing as RelayStatus;
const LINK = 'starorg-codex://relay/join?v=1&relay=https%3A%2F%2Frelay.example.org&room=alpha&invite=0123456789abcdef0123456789abcdef';

test('the Rust sample of a build without the relay says so and holds nothing', () => {
  assert.equal(unavailable.available, false);
  assert.equal(unavailable.settings.enabled, false);
  assert.equal(unavailable.host, null);
  assert.equal(unavailable.sign_in.signed_in, false);
  assert.deepEqual(unavailable.groups, []);
  assert.equal(sharing.available, true);
});

test('availability fails closed: no status, or no field, is not available', () => {
  assert.equal(relayAvailable(null), false);
  assert.equal(relayAvailable(undefined), false);
  assert.equal(relayAvailable({} as RelayStatus), false);
  assert.equal(relayAvailable(unavailable), false);
  assert.equal(relayAvailable(sharing), true);
});

test('without the relay: no indicator, no "sends to" host, the local privacy note', () => {
  // Even a status that would share everywhere else shows nothing once the build has no relay.
  const would = { ...sharing, available: false };
  assert.equal(indicatorView(would), null);
  assert.equal(relaySendsTo(would), null);
  assert.equal(sharingNote(would), 'local');
  assert.equal(indicatorView(unavailable), null);
  assert.equal(relaySendsTo(unavailable), null);
  assert.equal(sharingNote(unavailable), 'local');
  assert.equal(sharingNote(null), 'local');
  // With the relay, as before.
  assert.equal(indicatorView(sharing)?.label, 'Sharing to alpha');
  assert.equal(relaySendsTo(sharing), sharing.host);
  assert.equal(sharingNote(sharing), 'sharing');
  assert.equal(sharingNote({ ...sharing, groups: sharing.groups.map((g) => ({ ...g, sends: false })) }), 'nothing_chosen');
});

test('Find a setting lists the relay entry only in a build with the relay', () => {
  const ids = (relay?: boolean) => searchSettings('relay', false, relay).hits.map((e) => e.id);
  assert.ok(!ids().includes('relay'), 'hidden by default');
  assert.ok(!ids(false).includes('relay'));
  assert.ok(ids(true).includes('relay'));
  assert.ok(!searchSettings('share team', true, false).hits.some((e) => e.id === 'relay'));
  // Other entries are unaffected.
  assert.ok(searchSettings('telemetry', false, false).hits.some((e) => e.id === 'telemetry'));
});

test('the browser mock with ?relay=unavailable refuses every change and every link', async () => {
  const failures: string[] = [];
  const m = createRelayMock(
    { status: samples.relay_status, sharing, unavailable, demo: 'unavailable', pendingLink: LINK },
    {
      fail: (code, message) => {
        failures.push(`${code}: ${message}`);
        throw new Error(message);
      },
      log: () => assert.fail('no Activity line'),
      telemetryOn: () => true,
    },
  );
  const h = m.handlers;
  assert.deepEqual(await h.relay_status({}), unavailable);
  assert.deepEqual(await h.relay_retry({}), unavailable);
  assert.deepEqual(await h.relay_cancel_sign_in({}), unavailable);
  assert.equal(await h.relay_pending_link({}), null, 'a link waiting at start is not held');
  const check = await h.relay_parse_link({ req: { link: LINK } });
  assert.equal(check.join, null);
  assert.equal(check.refused?.reason, 'not_available');
  const calls: (() => unknown)[] = [
    () => h.relay_sign_in({}),
    () => h.relay_sign_out({}),
    () => h.relay_paste_token({ req: { token: 'a.b.c' } }),
    () => h.relay_accept_join({ req: { link: LINK } }),
    () => h.set_relay_settings({ req: { settings: unavailable.settings, password: null } }),
  ];
  for (const c of calls) assert.throws(c);
  assert.equal(failures.length, calls.length);
  for (const f of failures) assert.equal(f, `not-implemented: ${RELAY_NOT_AVAILABLE}`);
  // No event of any kind.
  m.onRelay(() => assert.fail('no relay event'));
  m.onRelayLink(() => assert.fail('no link event'));
  m.deliverLink(LINK);
});

test('the browser mock still has the relay without the flag', async () => {
  const m = createRelayMock(
    { status: samples.relay_status, sharing, unavailable },
    { fail: (_c, msg) => { throw new Error(msg); }, log: () => {}, telemetryOn: () => true },
  );
  assert.equal((await m.handlers.relay_status({})).available, true);
});
