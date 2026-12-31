// What a part needs before it is offered (lib/designer/partConditions.ts): party parts a relay room,
// Navigation parts Navigation on; hidden rows out of the groups, the counts and the search; one foot
// line per unmet need; the Build on screen kit carries the needs and the facts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALL_MET, NEEDS, NEED_TABLE, NO_FACTS, designNeeds, factsFromPlugins, factsFromRelay, gate, metFrom, navigationOn, overlayNeeds, panelNeeds, readFacts, readNeeds, relayFacts, type NeedsMet } from '../src/lib/designer/partConditions.ts';
import { BUILTIN_PANELS, PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { panelOffers } from '../src/lib/designer/overlayEdit.ts';
import { arrangeKit, readStart } from '../src/lib/designer/overlayArrange.ts';
import { newOnScreen } from '../src/lib/designer/overlayDesigns.ts';
import { partGroups, searchParts } from '../src/lib/designer/partList.ts';
import { TEAM_KINDS, type Panel } from '../src/lib/designer/panel.ts';
import type { PluginList } from '../src/lib/contract/plugins.ts';

const NONE: NeedsMet = metFrom(NO_FACTS);
const refsOf = (g: string) => Object.keys(PANEL_GROUPS.find((x) => x.id === g)!.panels);
const rows = () => [{ ref: null, name: 'Alerts in words', from: 'cards, only while an alert shows', needs: [] as const }, ...panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from, needs: panelNeeds(o.panel) }))];

test('the table: every need has its kinds and words; party kinds are the team kinds', () => {
  assert.deepEqual([...NEEDS], ['relay', 'navigation']);
  assert.deepEqual(NEED_TABLE.relay.kinds, TEAM_KINDS);
  assert.deepEqual(NEED_TABLE.navigation.kinds, ['nav_strip', 'nav_radar', 'daylight']);
  for (const n of NEEDS) for (const k of ['why', 'parts', 'overlays'] as const) assert.ok(NEED_TABLE[n][k].length > 5, `${n} ${k}`);
  assert.deepEqual(ALL_MET, { relay: true, navigation: true });
});

test('the built-in panels: each Team one needs the relay, each Navigation one Navigation, no other one anything', () => {
  for (const [ref, p] of Object.entries(BUILTIN_PANELS)) {
    const want = refsOf('team').includes(ref) ? ['relay'] : refsOf('nav').includes(ref) ? ['navigation'] : [];
    assert.deepEqual(panelNeeds(p), want, ref);
  }
  assert.equal(refsOf('team').length, 7);
  assert.deepEqual(refsOf('nav'), ['builtin-nav-strip', 'builtin-nav-way', 'builtin-nav-radar', 'builtin-nav-light']);
  // The timers run with Live telemetry off and need no plugin: always offered.
  assert.deepEqual(refsOf('timers'), ['builtin-timers', 'builtin-timers-started']);
});

test('a panel of your own: a team part anywhere, in a stack or another shape, counts', () => {
  const at = [0, 0, 24, 24] as [number, number, number, number];
  const own = (elements: unknown[], shapes?: unknown): Panel => ({ elements, ...(shapes ? { shapes } : {}) }) as unknown as Panel;
  assert.deepEqual(panelNeeds(own([{ kind: 'text', at, text: 'Hi' }])), []);
  assert.deepEqual(panelNeeds(own([{ kind: 'stack', at, cases: [{ when: { signal: 'x', is: true }, elements: [{ kind: 'help', at }] }], else: [{ kind: 'nav_radar', at }] }])), ['relay', 'navigation']);
  assert.deepEqual(panelNeeds(own([{ kind: 'text', at, text: 'Hi' }], { column: { elements: [{ kind: 'squad', at }] } })), ['relay']);
  assert.deepEqual(panelNeeds(null), []);
});

test('the ready-made overlays: Navigation needs Navigation, the rest nothing; a missing panel needs nothing', () => {
  const needs = Object.fromEntries(BUILTIN_OVERLAYS.map((b) => [b.design.id, overlayNeeds(b.design, (r) => BUILTIN_PANELS[r])]));
  assert.deepEqual(needs['builtin-overlay-navigation'], ['navigation']);
  for (const [id, n] of Object.entries(needs)) if (id !== 'builtin-overlay-navigation') assert.deepEqual(n, [], id);
  const party = { pages: [{ id: 'p', name: 'P', parts: [{ id: 'a', panel: 'builtin-party', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' as const }, { id: 'b', panel: 'gone', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' as const }] }] };
  assert.deepEqual(overlayNeeds(party, (r) => BUILTIN_PANELS[r]), ['relay']);
  const g = gate(BUILTIN_OVERLAYS, (b) => overlayNeeds(b.design, (r) => BUILTIN_PANELS[r]), NONE, 'overlays');
  assert.equal(g.offered.length, BUILTIN_OVERLAYS.length - 1);
  assert.deepEqual(g.foot, [NEED_TABLE.navigation.overlays]);
});

test('offering: nothing met hides the team and Navigation rows, says why, and one foot line each', () => {
  const all = rows();
  const g = gate(all, (r) => r.needs, NONE);
  assert.equal(g.hidden.length, refsOf('team').length + refsOf('nav').length);
  assert.ok(g.hidden.every((h) => h.why.length === 1));
  assert.deepEqual(g.hidden.find((h) => h.it.ref === 'builtin-party')!.why, ['Needs a relay room']);
  assert.deepEqual(g.foot, [NEED_TABLE.relay.parts, NEED_TABLE.navigation.parts]);
  assert.deepEqual(gate(all, (r) => r.needs, ALL_MET), { offered: all, hidden: [], foot: [] }, 'every need met: every row, no foot');
  const navOnly = gate(all, (r) => r.needs, { relay: false, navigation: true });
  assert.deepEqual(navOnly.foot, [NEED_TABLE.relay.parts]);
  assert.ok(navOnly.offered.some((r) => r.ref === 'builtin-nav-radar'));
});

test('hidden rows: not in the groups, the counts or the search; a group with nothing left is gone', () => {
  const g = gate(rows(), (r) => r.needs, NONE);
  const groups = partGroups(g.offered);
  assert.ok(!groups.some((x) => x.id === 'built-in:Team' || x.id === 'built-in:Navigation'), groups.map((x) => x.id).join());
  assert.equal(groups.reduce((n, x) => n + x.rows.length, 0), rows().length - g.hidden.length);
  for (const q of ['party', 'squad', 'help', 'radar', 'heading strip']) assert.equal(searchParts(groups, q).hits, 0, q);
  assert.ok(searchParts(partGroups(rows()), 'party').hits >= 3, 'met: found');
});

test('the facts: from the relay status, the plugin list and the relay event', () => {
  assert.deepEqual(relayFacts(null), { relay_plugin: false, relay_room: false });
  assert.deepEqual(relayFacts({ available: true, plugin: true, publisher: { state: 'connected' } }), { relay_plugin: true, relay_room: true });
  assert.deepEqual(relayFacts({ available: false, plugin: true, publisher: { state: 'connected' } }).relay_plugin, false);
  assert.deepEqual(relayFacts({ available: true, plugin: true, publisher: { state: 'connecting' } }).relay_room, false);
  assert.equal(metFrom({ relay_plugin: true, relay_room: false, navigation: true }).relay, false, 'on, not in a room');
  assert.equal(metFrom({ relay_plugin: false, relay_room: true, navigation: false }).relay, false, 'in a room, plugin off');
  assert.deepEqual([navigationOn('on'), navigationOn('unknown'), navigationOn('off'), navigationOn('loading'), navigationOn('unavailable')], [true, true, false, false, false]);
  const row = (id: string, enabled: boolean) => ({ id, enabled, state: { state: 'running' } });
  const list = { plugins: [row('tools.starorg.relay', true), row('tools.starorg.nav', false)] } as unknown as PluginList;
  assert.deepEqual(factsFromPlugins(NO_FACTS, list), { relay_plugin: true, relay_room: false, navigation: false });
  assert.deepEqual(factsFromRelay(NO_FACTS, { publisher: { state: 'connected' } }), { ...NO_FACTS, relay_room: true });
  assert.deepEqual(factsFromRelay({ ...NO_FACTS, relay_room: true }, { publisher: { state: 'off' } }).relay_room, false);
  assert.deepEqual(readFacts({ relay_plugin: true, relay_room: false, navigation: true, x: 1 }), { relay_plugin: true, relay_room: false, navigation: true });
  for (const bad of [null, [], {}, { relay_plugin: 1, relay_room: false, navigation: true }]) assert.equal(readFacts(bad), null);
  assert.deepEqual(readNeeds(['navigation', 'relay', 'nope', 'relay']), ['relay', 'navigation']);
  assert.deepEqual(readNeeds('relay'), []);
});

test('Build on screen: the kit carries each row’s needs and the facts; the window reads them back', () => {
  const d = newOnScreen('overlay-1', 'Mine', { w: 1920, h: 1080 });
  const kit = arrangeKit(d, { own: {}, panels: {}, looks: {}, packs: [] }, null, { relay_plugin: true, relay_room: false, navigation: true });
  assert.deepEqual(kit.facts, { relay_plugin: true, relay_room: false, navigation: true });
  assert.deepEqual(kit.catalogue.find((c) => c.ref === 'builtin-party')!.needs, ['relay']);
  assert.ok(!('needs' in kit.catalogue.find((c) => c.ref === 'builtin-speed')!), 'nothing needed: no field');
  assert.ok(!('facts' in arrangeKit(d, { own: {}, panels: {}, looks: {}, packs: [] }, null)), 'a sample: none');
  const a = readStart({ session: 1, slot: 'overlay-1', monitor: { name: null, w: 1920, h: 1080 }, k: 1, page: 'page-1', rects: {}, keys: true, idle_s: 60, kit, draft: null })!;
  assert.deepEqual(a.facts, kit.facts);
  assert.deepEqual(a.catalogue.find((c) => c.ref === 'builtin-nav-radar')!.needs, ['navigation']);
  const g = gate(a.catalogue, (r) => r.needs ?? [], metFrom(a.facts!));
  assert.ok(!g.offered.some((r) => r.ref === 'builtin-party') && g.offered.some((r) => r.ref === 'builtin-nav-radar'));
});

test('a player who only watches the team (See my team on, not sharing) is in the room: party parts show for them', async () => {
  const { SAMPLE_TEAM, teamHidden } = await import('../src/lib/designer/team.ts');
  // What the backend sends for a view-only connection (relay/tests/team.rs
  // `watching_the_team_only_reads_as_connected`): connected, no member name; the team link live.
  const watching = { available: true, plugin: true, publisher: { state: 'connected', room: 'alpha', member: null, members: null }, team: { on: true, mode: 'view', link: 'live' } };
  assert.equal(relayFacts(watching).relay_room, true);
  assert.equal(factsFromRelay(NO_FACTS, { publisher: watching.publisher }).relay_room, true);
  assert.equal(metFrom({ ...relayFacts(watching), navigation: false }).relay, true);
  // Over the game a team part goes only while the link is not live: a view's link is live.
  const team = { ...SAMPLE_TEAM, me: null, link: 'live' as const };
  assert.equal(teamHidden('target', { state: 'ok', team, at: 0, quiet: true }, null), false);
});

test('a cockpit needs what a panel behind a tab needs', () => {
  const team = { elements: [{ kind: TEAM_KINDS[0], at: [0, 0, 24, 24] }] } as never;
  const d = { pages: [{ id: 'p', name: 'P', forms: {}, panels: [{ id: 'x', panel: 'plain', tabs: ['team'] }] }] };
  assert.deepEqual(designNeeds(d, (r) => (r === 'team' ? team : { elements: [] })), ['relay']);
  assert.deepEqual(designNeeds(d, () => ({ elements: [] })), []);
});
