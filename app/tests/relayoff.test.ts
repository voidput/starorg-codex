// A build without the relay (RelayStatus.available false; the app's `relay` cargo feature, in no
// shipped build since 2.3): no relay control, sentence or search entry anywhere, and the
// browser mock's `?relay=unavailable` answers like the Rust host. Synthetic values only.
// Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { indicatorView, relayAvailable, relaySendsTo, sharingNote } from '../src/lib/relay.ts';
import { RELAY_NOT_AVAILABLE, createRelayMock } from '../src/lib/contract/mock-relay.ts';
import { searchSettings } from '../src/lib/settings.ts';
import type { RelayStatus } from '../src/lib/contract/relay.ts';
import type { PluginList } from '../src/lib/contract/plugins.ts';
import { moreRows } from '../src/components/wizard/extras.ts';
import { NAV_PLUGIN, RELAY_PLUGIN, notInstalled, pluginAbsent } from '../src/lib/plugins.ts';
import { ALL_MET, designNeeds, factsFromPlugins, gate, metFrom, offeredDesigns, overlayNeeds, readFacts, relayFacts } from '../src/lib/designer/partConditions.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';
import { TEAM_ABSENT } from '../src/lib/designer/team.ts';
import { navItems } from '../src/lib/nav.ts';
import { WHATS_NEW } from '../src/lib/whatsNew.ts';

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

// ---- since 2.3: no row in the Plugins list ----------------------------------------------------

const listed = samples.plugins_list as PluginList;
const without: PluginList = { ...listed, plugins: listed.plugins.filter((p) => p.id !== RELAY_PLUGIN) };

test('a read list without the row says the relay is not here; a missing or broken list says nothing', () => {
  assert.equal(pluginAbsent(listed, RELAY_PLUGIN), false);
  assert.equal(pluginAbsent(without, RELAY_PLUGIN), true);
  assert.equal(pluginAbsent(null, RELAY_PLUGIN), false);
  assert.equal(pluginAbsent({ ...without, plugins: [], error: 'The plugins could not be started.' }, RELAY_PLUGIN), false);
  assert.equal(pluginAbsent(without, NAV_PLUGIN), false);
});

test('no page, palette words, search entry or news line offers it', () => {
  const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  // The Team relay page goes with `share.without`, which asks `pluginAbsent`; an old link to it moves on.
  assert.ok(!navItems(true, true, { devices: true, without: ['share-relay'] }).some((i) => i.id === 'share-relay'));
  assert.match(src('lib/stores/shareState.svelte.ts'), /pluginAbsent\(plugins\.list, id\)/);
  assert.match(src('components/screens/SharePage.svelte'), /pluginAbsent\(plugins\.list, RELAY_PLUGIN\)\) app\.go\('tele-sharing'\)/);
  for (const i of navItems(true, true, { devices: true, without: ['share-relay'] })) assert.doesNotMatch(i.description, /relay|your team/i, i.id);
  for (const q of ['relay', 'team relay', 'room']) assert.ok(!searchSettings(q, true, false, true).hits.some((e) => /relay/i.test(JSON.stringify(e))), q);
  assert.ok(!WHATS_NEW.some((n) => /relay/i.test(JSON.stringify(n))));
});

test('team parts: gated with the reason, never with "while you are in a relay room"', () => {
  const nav = { relay_plugin: false, relay_room: false, navigation: true };
  assert.deepEqual(relayFacts(unavailable), { relay_plugin: false, relay_room: false, relay_absent: true });
  assert.ok(!('relay_absent' in relayFacts(null)), 'not read yet: not said');
  const facts = factsFromPlugins(nav, without);
  assert.equal(facts.relay_absent, true);
  assert.ok(!('relay_absent' in factsFromPlugins(facts, listed)), 'a list with the row takes it back');
  assert.deepEqual(readFacts(JSON.parse(JSON.stringify(facts))), facts, 'through the kit of the overlay window');
  const met = metFrom(facts);
  assert.deepEqual(met.absent, ['relay']);
  const parts = gate([{ needs: ['relay'] as const }, { needs: [] }], (x) => x.needs, met);
  assert.equal(parts.offered.length, 1);
  assert.deepEqual(parts.foot, ['Party parts need the relay plugin, which is not installed.']);
  assert.deepEqual(gate([{ needs: ['relay'] as const }], (x) => x.needs, metFrom({ ...nav })).foot, ['Party parts appear while you are in a relay room.']);
  assert.equal(ALL_MET.absent, undefined);
});

test('the ready-made cockpits made of team parts are known, and no ready-made overlay is', () => {
  const panelOf = (r: string) => BUILTIN_PANELS[r];
  const team = BUILTIN_DESIGNS.filter((b) => designNeeds(b.design, panelOf).includes('relay')).map((b) => b.design.id);
  assert.deepEqual(team.sort(), ['builtin-design-everywhere', 'builtin-design-team']);
  // Everywhere: the Team page, and one place and one tab on Targets. The other pages have none.
  const every = BUILTIN_DESIGNS.find((b) => b.design.id === 'builtin-design-everywhere')!.design;
  assert.deepEqual(every.pages.filter((p) => designNeeds({ pages: [p] }, panelOf).includes('relay')).map((p) => p.id), ['targets', 'team']);
  assert.ok(!BUILTIN_OVERLAYS.some((b) => overlayNeeds(b.design, panelOf).includes('relay')));
});

test('the panel editor says it on every surface', () => {
  for (const r of surfaceReport(BUILTIN_PANELS['builtin-party']!, undefined, false).filter((x) => x.surface !== 'display')) {
    assert.ok(r.reasons.some((x) => x.startsWith('The team parts need the relay plugin')), r.surface);
    assert.ok(!r.reasons.some((x) => /Teammates switch|teammates' data/.test(x)), r.surface);
  }
  assert.ok(!surfaceReport(BUILTIN_PANELS['builtin-party']!).some((r) => r.reasons.some((x) => /relay plugin/.test(x))));
  assert.match(TEAM_ABSENT, /not installed/);
});

test('a relay plugin that is not installed is offered nowhere but in the Plugins list', () => {
  const as = (installed: unknown): PluginList => ({ ...listed, plugins: listed.plugins.map((p) => (p.id === RELAY_PLUGIN ? ({ ...p, package: { state: 'x', text: '', installed } } as typeof p) : p)) });
  const [not, is] = [as(null), as({ version: '2.0.0' })];
  assert.deepEqual([not, is, listed, without, null].map((l) => notInstalled(l, RELAY_PLUGIN)), [true, false, false, true, false]);
  const rows = (l: PluginList) => moreRows(l.plugins).map((r) => r.id);
  assert.ok(!rows(not).includes(RELAY_PLUGIN) && rows(is).includes(RELAY_PLUGIN), 'setup');
  const none = { relay_plugin: false, relay_room: false, navigation: true };
  const offered = (l: PluginList, keep?: string) => offeredDesigns(BUILTIN_DESIGNS, (r) => BUILTIN_PANELS[r], metFrom(factsFromPlugins(none, l)), keep);
  const gone = BUILTIN_DESIGNS.filter((b) => !offered(not).includes(b));
  assert.deepEqual(gone.map((b) => b.design.name), ['Team']);
  assert.equal(offered(is).length, BUILTIN_DESIGNS.length);
  assert.ok(offered(not, gone[0]!.design.id).includes(gone[0]!), 'chosen already: it stays in the list');
});
