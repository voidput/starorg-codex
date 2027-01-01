// What a part needs before it is offered (lib/designer/partConditions.ts): Navigation
// parts Navigation on; hidden rows out of the groups, the counts and the search; one foot
// line per unmet need; the Build on screen kit carries the needs and the facts.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ALL_MET, NEEDS, NEED_TABLE, NO_FACTS, factsFromPlugins, gate, metFrom, navigationOn, overlayNeeds, panelNeeds, readFacts, readNeeds, type NeedsMet } from '../src/lib/designer/partConditions.ts';
import { BUILTIN_PANELS, PANEL_GROUPS } from '../src/lib/designer/builtins/index.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { panelOffers } from '../src/lib/designer/overlayEdit.ts';
import { arrangeKit, readStart } from '../src/lib/designer/overlayArrange.ts';
import { newOnScreen } from '../src/lib/designer/overlayDesigns.ts';
import { partGroups, searchParts } from '../src/lib/designer/partList.ts';
import type { Panel } from '../src/lib/designer/panel.ts';
import type { PluginList } from '../src/lib/contract/plugins.ts';

const NONE: NeedsMet = metFrom(NO_FACTS);
const refsOf = (g: string) => Object.keys(PANEL_GROUPS.find((x) => x.id === g)!.panels);
const rows = () => [{ ref: null, name: 'Alerts in words', from: 'cards, only while an alert shows', needs: [] as const }, ...panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from, needs: panelNeeds(o.panel) }))];

test('the table: every need has its kinds and words', () => {
  assert.deepEqual([...NEEDS], ['navigation']);
  assert.deepEqual(NEED_TABLE.navigation.kinds, ['nav_strip', 'nav_radar', 'daylight']);
  for (const n of NEEDS) for (const k of ['why', 'parts', 'overlays'] as const) assert.ok(NEED_TABLE[n][k].length > 5, `${n} ${k}`);
  assert.deepEqual(ALL_MET, { navigation: true });
});

test('the built-in panels: each Navigation one needs Navigation, no other one anything', () => {
  for (const [ref, p] of Object.entries(BUILTIN_PANELS)) {
    const want = refsOf('nav').includes(ref) ? ['navigation'] : [];
    assert.deepEqual(panelNeeds(p), want, ref);
  }
  assert.deepEqual(refsOf('nav'), ['builtin-nav-strip', 'builtin-nav-way', 'builtin-nav-radar', 'builtin-nav-light']);
  // The timers run with Live telemetry off and need no plugin: always offered.
  assert.deepEqual(refsOf('timers'), ['builtin-timers', 'builtin-timers-started']);
});

test('a panel of your own: a Navigation part anywhere, in a stack or another shape, counts', () => {
  const at = [0, 0, 24, 24] as [number, number, number, number];
  const own = (elements: unknown[], shapes?: unknown): Panel => ({ elements, ...(shapes ? { shapes } : {}) }) as unknown as Panel;
  assert.deepEqual(panelNeeds(own([{ kind: 'text', at, text: 'Hi' }])), []);
  assert.deepEqual(panelNeeds(own([{ kind: 'stack', at, cases: [{ when: { signal: 'x', is: true }, elements: [{ kind: 'text', at, text: 'Hi' }] }], else: [{ kind: 'nav_radar', at }] }])), ['navigation']);
  assert.deepEqual(panelNeeds(own([{ kind: 'text', at, text: 'Hi' }], { column: { elements: [{ kind: 'nav_strip', at }] } })), ['navigation']);
  assert.deepEqual(panelNeeds(null), []);
});

test('the ready-made overlays: Navigation needs Navigation, the rest nothing; a missing panel needs nothing', () => {
  const needs = Object.fromEntries(BUILTIN_OVERLAYS.map((b) => [b.design.id, overlayNeeds(b.design, (r) => BUILTIN_PANELS[r])]));
  assert.deepEqual(needs['builtin-overlay-navigation'], ['navigation']);
  for (const [id, n] of Object.entries(needs)) if (id !== 'builtin-overlay-navigation') assert.deepEqual(n, [], id);
  const own = { pages: [{ id: 'p', name: 'P', parts: [{ id: 'a', panel: 'builtin-nav-radar', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' as const }, { id: 'b', panel: 'gone', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' as const }] }] };
  assert.deepEqual(overlayNeeds(own, (r) => BUILTIN_PANELS[r]), ['navigation']);
  const g = gate(BUILTIN_OVERLAYS, (b) => overlayNeeds(b.design, (r) => BUILTIN_PANELS[r]), NONE, 'overlays');
  assert.equal(g.offered.length, BUILTIN_OVERLAYS.length - 1);
  assert.deepEqual(g.foot, [NEED_TABLE.navigation.overlays]);
});

test('offering: nothing met hides the Navigation rows, says why, and one foot line', () => {
  const all = rows();
  const g = gate(all, (r) => r.needs, NONE);
  assert.equal(g.hidden.length, refsOf('nav').length);
  assert.ok(g.hidden.every((h) => h.why.length === 1));
  assert.deepEqual(g.hidden.find((h) => h.it.ref === 'builtin-nav-radar')!.why, [NEED_TABLE.navigation.why]);
  assert.deepEqual(g.foot, [NEED_TABLE.navigation.parts]);
  assert.deepEqual(gate(all, (r) => r.needs, ALL_MET), { offered: all, hidden: [], foot: [] }, 'every need met: every row, no foot');
});

test('hidden rows: not in the groups, the counts or the search; a group with nothing left is gone', () => {
  const g = gate(rows(), (r) => r.needs, NONE);
  const groups = partGroups(g.offered);
  assert.ok(!groups.some((x) => x.id === 'built-in:Navigation'), groups.map((x) => x.id).join());
  assert.equal(groups.reduce((n, x) => n + x.rows.length, 0), rows().length - g.hidden.length);
  for (const q of ['radar', 'heading strip']) assert.equal(searchParts(groups, q).hits, 0, q);
  assert.ok(searchParts(partGroups(rows()), 'radar').hits >= 1, 'met: found');
});

test('the facts: from the plugin list', () => {
  assert.deepEqual([navigationOn('on'), navigationOn('unknown'), navigationOn('off'), navigationOn('loading'), navigationOn('unavailable')], [true, true, false, false, false]);
  const row = (id: string, enabled: boolean) => ({ id, enabled, state: { state: 'running' } });
  const list = { plugins: [row('tools.starorg.bridge', true), row('tools.starorg.nav', false)] } as unknown as PluginList;
  assert.deepEqual(factsFromPlugins(NO_FACTS, list), { navigation: false });
  assert.deepEqual(readFacts({ navigation: true, x: 1 }), { navigation: true });
  for (const bad of [null, [], {}, { navigation: 1 }]) assert.equal(readFacts(bad), null);
  assert.deepEqual(readNeeds(['navigation', 'nope', 'navigation']), ['navigation']);
  assert.deepEqual(readNeeds('navigation'), []);
});

test('Build on screen: the kit carries each row’s needs and the facts; the window reads them back', () => {
  const d = newOnScreen('overlay-1', 'Mine', { w: 1920, h: 1080 });
  const kit = arrangeKit(d, { own: {}, panels: {}, looks: {}, packs: [] }, null, { navigation: false });
  assert.deepEqual(kit.facts, { navigation: false });
  assert.ok(!('needs' in kit.catalogue.find((c) => c.ref === 'builtin-speed')!), 'nothing needed: no field');
  assert.ok(!('facts' in arrangeKit(d, { own: {}, panels: {}, looks: {}, packs: [] }, null)), 'a sample: none');
  const a = readStart({ session: 1, slot: 'overlay-1', monitor: { name: null, w: 1920, h: 1080 }, k: 1, page: 'page-1', rects: {}, keys: true, idle_s: 60, kit, draft: null })!;
  assert.deepEqual(a.facts, kit.facts);
  assert.deepEqual(a.catalogue.find((c) => c.ref === 'builtin-nav-radar')!.needs, ['navigation']);
  const g = gate(a.catalogue, (r) => r.needs ?? [], metFrom(a.facts!));
  assert.ok(!g.offered.some((r) => r.ref === 'builtin-nav-radar') && g.offered.some((r) => r.ref === 'builtin-speed'));
});
