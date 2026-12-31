// The Telemetry relay as a plugin the user installs (src/lib/relayslot.ts), and the browser mock's
// `?relayplugin=` states: the note and the import question once each, nothing ever started or
// consented to by them, a link that waits for the plugin, and a relay on the user's own network.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SECRETS_GO, addressConfirm, importText, linkNeeds, needsAddressConfirm, partOfStep, relayMissing, relaySlotBuild } from '../src/lib/relayslot.ts';
import { DEMO_JOIN_LINK, createRelayMock } from '../src/lib/contract/mock-relay.ts';
import { RELAY_PLUGIN_STATES, relayReviews, withRelayPackage, type RelayPluginDemo } from '../src/lib/contract/mock-relay-slot.ts';
import { givenTexts, heldChip, packageReady, stateHelp } from '../src/lib/pluginPackages.ts';
import { pluginMark } from '../src/lib/plugins.ts';
import type { PluginInfo, PluginList } from '../src/lib/contract/plugins.ts';
import type { RelayStatus } from '../src/lib/contract/relay.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));

function mock(demo: RelayPluginDemo, state: string, relay: string | null = null) {
  const pkg = { state };
  const m = createRelayMock(
    { status: samples.relay_status, sharing: samples.relay_status_sharing, team: samples.relay_team, demo: relay, pluginOff: false },
    { fail: (code, message) => { throw { code, message }; }, log: () => {}, telemetryOn: () => true, slot: { demo, state: () => pkg.state } },
  );
  return { m, h: m.handlers, pkg, status: () => m.handlers.relay_status({}) as RelayStatus };
}

test('the build fact is the row: a built-in relay has no package', () => {
  assert.equal(relaySlotBuild(samples.plugins_list as PluginList), false);
  assert.equal(relayMissing(null), false);
});

test('built in: nothing to ask, every change refused', async () => {
  const m = createRelayMock({ status: samples.relay_status }, { fail: (code, message) => { throw { code, message }; }, log: () => {}, telemetryOn: () => false });
  assert.deepEqual(await m.handlers.relay_slot({}), samples.relay_slot);
  assert.throws(() => m.handlers.relay_slot_answer({ req: { answer: 'use_saved' } }));
  assert.throws(() => m.handlers.relay_forget_saved({}));
});

test('the note shows once and only without the plugin; the import question once after the install', async () => {
  const { h, pkg, status } = mock('note', 'not_installed');
  assert.equal((await h.relay_slot({})).note, true);
  assert.equal((await h.relay_slot_answer({ req: { answer: 'note_seen' } })).note, false);
  assert.equal((await h.relay_slot({})).import, null);
  pkg.state = 'ready';
  const ask = (await h.relay_slot({})).import!;
  assert.deepEqual(ask, { relay: 'relay.example.org', room: 'alpha' });
  assert.match(importText(ask), /relay\.example\.org, room alpha.*stay off until you start them/);
  const after = await h.relay_slot_answer({ req: { answer: 'use_saved' } });
  assert.equal(after.import, null);
  const s = status();
  assert.deepEqual([s.settings.room, s.sign_in.signed_in, s.settings.enabled, s.settings.team, s.ask, s.was_on], ['alpha', true, false, false, null, false]);
});

test('start fresh takes nothing over; a keyring that does not answer leaves the question', async () => {
  const a = mock('import', 'ready');
  await a.h.relay_slot_answer({ req: { answer: 'start_fresh' } });
  assert.deepEqual([(await a.h.relay_slot({})).import, a.status().settings.address], [null, '']);
  const b = mock('locked', 'ready');
  assert.throws(() => b.h.relay_slot_answer({ req: { answer: 'use_saved' } }), (e: { message: string }) => /unlock it and try again/.test(e.message));
  assert.ok((await b.h.relay_slot({})).import);
});

test('without the plugin nothing of the relay is on, whatever was; the team says what it needs', async () => {
  const { h, status } = mock('none', 'not_installed', 'sharing');
  const s = status();
  assert.deepEqual([s.available, s.plugin, s.settings.enabled, s.preview], [true, false, false, null]);
  assert.equal((await h.relay_team({})).help.why_off, 'no_plugin');
  assert.throws(() => h.relay_sign_in({}));
});

test('removing the saved sign-in ends sharing and takes the door, and needs no plugin', async () => {
  const { h, pkg, status } = mock('installed', 'ready', 'sharing');
  await h.relay_forget_saved({});
  const s = status();
  assert.deepEqual([s.settings.enabled, s.sign_in.signed_in, s.door], [false, false, null]);
  pkg.state = 'not_installed';
  assert.equal((await h.relay_slot_answer({ req: { answer: 'forget_address' } })).slot, true);
});

test('a join link waits for the plugin and opens after the install', async () => {
  const { h, pkg } = mock('none', 'not_installed');
  const why = (await h.relay_parse_link({ req: { link: DEMO_JOIN_LINK } })).refused!;
  const n = linkNeeds(why.reason, why.message)!;
  assert.equal(n.install, true);
  assert.match(n.text, /kept for 10 minutes/);
  pkg.state = 'blocked_by_starorg';
  const held = (await h.relay_parse_link({ req: { link: DEMO_JOIN_LINK } })).refused!;
  assert.deepEqual([linkNeeds(held.reason, held.message)!.install, /Stopped by StarOrg/.test(linkNeeds(held.reason, held.message)!.text)], [false, true]);
  pkg.state = 'ready';
  assert.ok((await h.relay_parse_link({ req: { link: DEMO_JOIN_LINK } })).join);
  assert.equal(linkNeeds('bad_room'), null);
  assert.equal(linkNeeds(undefined), null);
});

test('a relay on the own network is asked about once, by its address', async () => {
  const { h } = mock('private', 'ready', 'ready');
  const need = await h.relay_check_address({});
  assert.equal(needsAddressConfirm(need), true);
  assert.ok(addressConfirm(need).lines[0]!.includes(need.origin));
  assert.match(addressConfirm({ ...need, private: false, loopback: true }).title, /on this PC/);
  assert.throws(() => h.relay_confirm_address({ req: { ...need, origin: 'https://other.example.org' } }));
  await h.relay_confirm_address({ req: need });
  assert.equal(needsAddressConfirm(await h.relay_check_address({})), false);
  assert.equal(needsAddressConfirm(null), false);
});

// The backend removes them whatever is answered (`keeping_what_it_saved_keeps_no_sign_in`), so the
// question about what it saved must not take them in.
test('removing the relay plugin says that the sign-in always goes', () => {
  assert.equal(SECRETS_GO, 'The relay sign-in and room password are always removed.');
  const read = (f: string) => readFileSync(new URL(`../src/components/settings/plugins/${f}.svelte`, import.meta.url), 'utf8');
  const [question] = read('SavedDialog').split("What it saved on this PC</legend>")[1]!.split('</fieldset>');
  assert.ok(question!.includes('SAVED_CHOICES') && !/sign-in|RELAY_PLUGIN/.test(question!));
  // Outside that question, and only for the relay.
  const page = read('PackagePluginPage');
  assert.match(page, /{#if isRelay}\s*<div[^>]*>\s*<p>{SECRETS_GO}<\/p>/);
  assert.match(page, /const signsIn = \$derived\(!isRelay &&/);
});

test("the page opens where the wizard's step was", () => {
  assert.deepEqual((['relay', 'room', 'sign_in', 'groups', 'review', 'missing'] as const).map(partOfStep), ['join', 'join', 'sign_in', 'data', null, null]);
});

// One dialog for every package; these lines are the relay's own.
test('an update of the relay says that sharing ends, and a review says that GitHub is asked', () => {
  const dialog = readFileSync(new URL('../src/components/settings/plugins/PluginReviewDialog.svelte', import.meta.url), 'utf8');
  assert.match(dialog, /{#if r\.id === RELAY_PLUGIN && r\.previous}<p[^>]*>{UPDATE_ENDS}/);
  assert.match(dialog, /!r\.private && lines\.some\(\(l\) => l\.kind === 'net' \|\| l\.kind === 'user_origin'\)/);
  assert.ok(dialog.includes('{#if follows}<p>{ASKS_GITHUB}</p>'));
  const { review, update } = relayReviews();
  assert.ok(review.lines.some((l) => l.kind === 'user_origin') && !review.previous && !!update.previous);
});

test('every state of the relay package has its words, and a stop offers no way round it', () => {
  const row = samples.plugins_list_packages.plugins[0] as PluginInfo;
  const base: PluginList = { api: '1', error: null, plugins: [{ ...row, id: 'tools.starorg.relay', name: 'Telemetry relay', enabled: false, state: { state: 'off' } }] };
  for (const s of RELAY_PLUGIN_STATES) {
    const p = withRelayPackage(base, s).plugins[0]!;
    const k = p.package!;
    const [ready, chip] = [packageReady(p), heldChip(p)];
    assert.equal(ready, k.state === 'ready', s);
    assert.equal(!!chip, !ready && !!k.installed, s);
    if (!ready) assert.ok(k.text && stateHelp(k.state)!.text, s);
    if (k.state === 'blocked_by_starorg' && k.installed) assert.equal(chip!.label, 'Stopped by StarOrg');
    const given = k.installed ? givenTexts(k.installed, String) : [];
    assert.equal(new Set(given).size, given.length, 'each line once: the page keys them by their text');
    const mark = pluginMark(p, [p]).words;
    assert.equal(mark, !k.installed ? 'not installed' : ready ? 'off' : 'needs attention', s);
  }
  assert.match(stateHelp('blocked_by_starorg')!.text, /nothing here can start it/);
});
