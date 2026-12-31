// The "Set up relay sharing" wizard's step logic (src/lib/relaywizard.ts): the five steps, what
// gates Next on each and the sentence saying what is missing, the sign-in skip, the review and
// the entry button's words; checked against the Rust mock's samples and the browser mock's
// flow. Synthetic values only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  WIZARD_STEPS,
  closeText,
  doorChecking,
  doorKept,
  entryLabel,
  finishLabel,
  initialDraft,
  isSetUp,
  looksLikeJoinLink,
  missingFor,
  nextStep,
  prevStep,
  reviewRows,
  KEYRING_CHECKING,
  sendingGroups,
  stepDone,
  stepLabel,
  wizardFromUrl,
} from '../src/lib/relaywizard.ts';
import { DEMO_JOIN_LINK, createRelayMock } from '../src/lib/contract/mock-relay.ts';
import type { RelayGroups, RelayStatus } from '../src/lib/contract/relay.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const off = samples.relay_status as RelayStatus;
const sharing = samples.relay_status_sharing as RelayStatus;
const groups = (on: string[]) => Object.fromEntries(['ship', 'pilot', 'flight', 'location', 'crime', 'contract', 'shard'].map((g) => [g, on.includes(g)])) as unknown as RelayGroups;

function mock() {
  const m = createRelayMock(
    { status: off },
    {
      fail: (code, message) => {
        throw Object.assign(new Error(message), { code });
      },
      log: () => {},
      telemetryOn: () => true,
    },
  );
  return m.handlers;
}

test('five fixed steps, "Step 2 of 5"', () => {
  assert.deepEqual([...WIZARD_STEPS], ['relay', 'room', 'sign_in', 'groups', 'review']);
  assert.equal(stepLabel('room'), 'Step 2 of 5: Room');
  assert.equal(stepLabel('review'), 'Step 5 of 5: Review');
});

test('the draft starts from what is saved: empty and every group off by default, never a password', () => {
  const d = initialDraft(off);
  assert.equal(d.address, '');
  assert.equal(d.room, '');
  assert.equal(d.password, '');
  assert.equal(d.member, '');
  assert.ok(Object.values(d.groups).every((v) => v === false));
  const s = initialDraft(sharing);
  assert.equal(s.room, sharing.settings.room);
  assert.equal(s.password, '');
  assert.deepEqual(initialDraft(null).groups, groups([]));
});

test('every gate is one plain sentence; nothing missing means Next is allowed', () => {
  const d = initialDraft(off);
  const relay = missingFor('relay', off, d);
  assert.match(relay!, /relay address/);
  assert.match(missingFor('relay', off, { ...d, address: DEMO_JOIN_LINK })!, /join link/);
  assert.equal(missingFor('relay', off, { ...d, address: 'wss://relay.example.org' }), null);
  assert.match(missingFor('room', off, d)!, /relay address/);
  assert.match(missingFor('sign_in', off, d)!, /Sign in/);
  assert.match(missingFor('groups', off, d)!, /at least one/);
  assert.equal(missingFor('review', off, d), null);
  assert.match(missingFor('relay', null, d)!, /Reading/);
  for (const step of WIZARD_STEPS) {
    const m = missingFor(step, off, d);
    if (m) assert.ok(m.endsWith('.') || m.endsWith('…'), step);
  }
});

test('room: a password, or a kept password or invite for this relay and room', () => {
  const base: RelayStatus = { ...off, origin: 'https://relay.example.org', host: 'relay.example.org', settings: { ...off.settings, address: 'https://relay.example.org', room: 'alpha' } };
  const d = { ...initialDraft(base) };
  assert.match(missingFor('room', base, { ...d, room: '' })!, /room name/);
  assert.match(missingFor('room', base, d)!, /password/);
  assert.equal(missingFor('room', base, { ...d, password: 'synthetic-pass' }), null);
  const invite = { ...base, door: 'invite' as const };
  assert.equal(doorKept(invite, d), true);
  assert.equal(missingFor('room', invite, d), null);
  // Another room typed: the kept invite does not belong to it.
  assert.equal(doorKept(invite, { ...d, room: 'bravo' }), false);
  assert.match(missingFor('room', invite, { ...d, room: 'bravo' })!, /password/);
});

test('room: while the keyring is being read for another caller, neither "kept" nor "enter the password"', () => {
  const base: RelayStatus = { ...off, origin: 'https://relay.example.org', host: 'relay.example.org', settings: { ...off.settings, address: 'https://relay.example.org', room: 'alpha' } };
  const checking: RelayStatus = { ...base, door: null, sign_in: { ...base.sign_in, checking: true } };
  const d = { ...initialDraft(checking) };
  assert.equal(doorChecking(checking, d), true);
  const m = missingFor('room', checking, d)!;
  assert.match(m, /Checking/);
  assert.doesNotMatch(m, /Enter the room password/);
  // A password typed: Next is allowed as always.
  assert.equal(missingFor('room', checking, { ...d, password: 'synthetic-pass' }), null);
  // Another room typed: nothing kept can belong to it, so the password is asked for.
  assert.equal(doorChecking(checking, { ...d, room: 'bravo' }), false);
  assert.match(missingFor('room', checking, { ...d, room: 'bravo' })!, /Enter the room password/);
  // The check is over: as before.
  assert.equal(doorChecking(base, d), false);
  assert.match(missingFor('room', base, d)!, /Enter the room password/);
});

test('sign-in: waiting gates Next; the step is skipped forward when signed in, never backward', () => {
  assert.match(missingFor('sign_in', { ...sharing, sign_in: { ...sharing.sign_in, signed_in: false, in_progress: true } }, initialDraft(sharing))!, /browser/);
  assert.match(missingFor('sign_in', { ...sharing, sign_in: { ...sharing.sign_in, signed_in: false, checking: true } }, initialDraft(sharing))!, /unlock prompt/);
  assert.equal(missingFor('sign_in', sharing, initialDraft(sharing)), null);
  assert.equal(nextStep('room', off), 'sign_in');
  assert.equal(nextStep('room', sharing), 'groups');
  assert.equal(nextStep('groups', sharing), 'review');
  assert.equal(nextStep('review', sharing), null);
  assert.equal(prevStep('groups'), 'sign_in');
  assert.equal(prevStep('relay'), null);
});

test('what to send: only groups that really send count (flight needs ship; crime sends nothing yet)', () => {
  assert.deepEqual(sendingGroups(off.groups, groups([])), []);
  assert.deepEqual(sendingGroups(off.groups, groups(['flight'])), []);
  assert.deepEqual(sendingGroups(off.groups, groups(['crime', 'contract'])), []);
  assert.deepEqual(sendingGroups(off.groups, groups(['flight', 'ship'])), ['ship', 'flight']);
  assert.deepEqual(sendingGroups(null, groups(['ship'])), []);
  const d = initialDraft(off);
  assert.match(missingFor('groups', off, { ...d, groups: groups(['flight']) })!, /at least one/);
  assert.equal(missingFor('groups', off, { ...d, groups: groups(['pilot']) }), null);
});

test('done marks come from what is saved; the review never says sharing is on before it is', () => {
  for (const step of WIZARD_STEPS) assert.equal(stepDone(step, off), false, step);
  assert.equal(stepDone('relay', sharing), true);
  assert.equal(stepDone('sign_in', sharing), true);
  assert.equal(stepDone('review', sharing), sharing.settings.enabled);
  const rows = reviewRows(off);
  assert.equal(rows.find((r) => r.label === 'Sent')!.value, 'Nothing');
  assert.equal(rows.find((r) => r.label === 'Signed in as')!.value, 'Not signed in');
  assert.ok(rows.every((r) => WIZARD_STEPS.includes(r.step)));
  const shared = reviewRows(sharing);
  assert.equal(shared.find((r) => r.label === 'Relay')!.value, sharing.host);
  assert.equal(finishLabel(false), 'Turn on sharing');
  assert.equal(finishLabel(true), 'Keep sharing on');
  assert.match(closeText(false), /was not turned on/);
  assert.match(closeText(true), /stays on/);
});

test('the review never says "not signed in" or "no password" while the keyring is being read', () => {
  const checking = { ...off, door: null, sign_in: { ...off.sign_in, signed_in: false, checking: true } };
  const rows = reviewRows(checking);
  assert.equal(rows.find((r) => r.label === 'Signed in as')!.value, KEYRING_CHECKING);
  assert.equal(rows.find((r) => r.label === 'Entry')!.value, KEYRING_CHECKING);
  assert.ok(!rows.some((r) => r.value === 'Not signed in' || r.value === 'No password or invite'));
  // Known before: shown as known.
  const known = reviewRows({ ...checking, door: 'password', sign_in: { ...checking.sign_in, signed_in: true, name: 'Test Pilot' } });
  assert.equal(known.find((r) => r.label === 'Signed in as')!.value, 'Test Pilot');
  assert.match(known.find((r) => r.label === 'Entry')!.value, /Room password/);
});

test('entry button words, join link detection and the mock switch', () => {
  assert.equal(isSetUp(off), false);
  assert.equal(entryLabel(off), 'Set up relay sharing');
  assert.equal(entryLabel(null), 'Set up relay sharing');
  assert.equal(entryLabel(sharing), 'Change relay setup');
  assert.equal(looksLikeJoinLink(` ${DEMO_JOIN_LINK}`), true);
  assert.equal(looksLikeJoinLink('wss://relay.example.org'), false);
  assert.equal(wizardFromUrl('?telemetry=on&relay=wizard'), true);
  assert.equal(wizardFromUrl('?relay=sharing'), false);
});

test('the whole flow against the browser mock: each step saves, nothing turns sharing on until the last button', async () => {
  const h = mock();
  let s = await h.relay_status({});
  let d = initialDraft(s);
  // 1. A join link is only parsed; accepting it fills the address and room, sharing stays off.
  const check = await h.relay_parse_link({ req: { link: DEMO_JOIN_LINK } });
  assert.equal(check.join?.host, 'relay.example.org');
  assert.equal((await h.relay_status({})).settings.address, '', 'parsing changes nothing');
  s = await h.relay_accept_join({ req: { link: DEMO_JOIN_LINK } });
  d = { ...d, address: s.settings.address, room: s.settings.room };
  assert.equal(missingFor('relay', s, d), null);
  assert.equal(s.settings.enabled, false);
  // 2. The invite is kept: no password needed.
  assert.equal(s.door, 'invite');
  assert.equal(missingFor('room', s, d), null);
  assert.equal(nextStep('room', s), 'sign_in');
  // 3. Sign in.
  assert.ok(missingFor('sign_in', s, d));
  s = await h.relay_sign_in({});
  assert.equal(missingFor('sign_in', s, d), null);
  assert.equal(s.settings.enabled, false);
  // 4. Groups: one that sends.
  d = { ...d, groups: groups(['ship']) };
  assert.equal(missingFor('groups', s, d), null);
  s = await h.set_relay_settings({ req: { settings: { ...s.settings, groups: d.groups }, password: null } });
  assert.equal(stepDone('groups', s), true);
  assert.equal(s.settings.enabled, false, 'no step before the last turns sharing on');
  assert.deepEqual(reviewRows(s).find((r) => r.label === 'Sent')!.value, 'Ship');
  // 5. Turn on sharing.
  s = await h.set_relay_settings({ req: { settings: { ...s.settings, enabled: true }, password: null } });
  assert.equal(stepDone('review', s), true);
  assert.equal(entryLabel(s), 'Change relay setup');
});

test('a bad address keeps the backend\'s own words', async () => {
  const h = mock();
  const s = await h.relay_status({});
  await assert.rejects(
    async () => h.set_relay_settings({ req: { settings: { ...s.settings, address: 'http://relay.example.org' }, password: null } }),
    /Relay address: an unencrypted address/,
  );
});
