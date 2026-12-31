// Several panels in one place (src/lib/designer/placeTabs.ts, designs.ts `tabs`) and every reader of
// a design's panel ids: export and import, packs, drafts.
import test from 'node:test';
import assert from 'node:assert/strict';
import { DESIGN_KIND, MAX_TABS, designPanelRefs, pageLeft, pageWithout, panelsIn, parseDesign, rangesFor, type Design } from '../src/lib/designer/designs.ts';
import { addTab, dropTab, openTab, shiftTab, tabAlarm } from '../src/lib/designer/placeTabs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { parsePanel, type Panel } from '../src/lib/designer/panel.ts';
import { FILE_MAX_BYTES, exportDesign, readShareText, buildPreview, applyImport } from '../src/lib/designer/share.ts';
import { shareDesign } from '../src/lib/designer/packItems.ts';
import { countUsed } from '../src/lib/designer/partList.ts';
import { toRuleValues } from '../src/lib/designer/values.ts';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';

const panel = (name: string, size: unknown, elements: unknown[] = []): Panel => {
  const r = parsePanel({ format: 'starorg-codex-panel', version: 1, name, size, elements });
  assert.ok(r.ok, name);
  return r.panel;
};
const PANELS: Record<string, Panel> = {
  a: panel('A', { default: [8, 4], min: [4, 2], max: [12, 6] }),
  b: panel('B', { default: [10, 6], min: [10, 5], max: [24, 12] }),
  c: panel('C', { default: [20, 8], min: [16, 8], max: [24, 12] }),
};
const sizeOf = (ref: string) => PANELS[ref]?.size ?? null;
const nameOf = (ref: string) => PANELS[ref]?.name ?? ref;
const make = (panels: unknown[], items: unknown[]): Design => parseDesign({ kind: DESIGN_KIND, id: 'design-a', name: 'Test', hints: { shape: 'wide', look: 'hud' }, pages: [{ id: 'p', name: 'P', panels, forms: { wide: items } }] })!.design;
const ONE = () => make([{ id: 'x', panel: 'a' }], [{ p: 'x', x: 0, y: 0, w: 8, h: 4 }]);

test('tabs are read once each, five beside the first, and none leaves no field', () => {
  const d = make([{ id: 'x', panel: 'a', tabs: ['a', 'b', 'b', 4, 'c', 'd', 'e', 'f', 'g'] }, { id: 'y', panel: 'a', tabs: [] }, { id: 'z', panel: 'a', tabs: 'b' }], []);
  assert.deepEqual(d.pages[0]!.panels, [{ id: 'x', panel: 'a', tabs: ['b', 'c', 'd', 'e', 'f'] }, { id: 'y', panel: 'a' }, { id: 'z', panel: 'a' }]);
  assert.equal(panelsIn(d.pages[0]!.panels[0]!).length, MAX_TABS);
  assert.deepEqual(designPanelRefs(d), ['a', 'b', 'c', 'd', 'e', 'f']);
  assert.equal(countUsed(d.pages[0]!.panels).b, 1);
});

test('the place takes what all its panels can take', () => {
  const d = make([{ id: 'x', panel: 'a', tabs: ['b'] }], []);
  assert.deepEqual(rangesFor(d.pages[0]!, sizeOf).x, { min: [10, 5], max: [12, 6] });
});

test('a tab added: the place grows to fit; one that shares no size, is there or has no room is refused', () => {
  const r = addTab(ONE(), 0, 'wide', 'x', 'b', sizeOf, nameOf);
  assert.ok(r.ok);
  assert.deepEqual(r.design.pages[0]!.panels, [{ id: 'x', panel: 'a', tabs: ['b'] }]);
  assert.deepEqual(r.design.pages[0]!.forms.wide, [{ p: 'x', x: 0, y: 0, w: 10, h: 5 }]);
  assert.equal(JSON.stringify(parseDesign(r.design)!.design), JSON.stringify(r.design));
  assert.equal(JSON.stringify(dropTab(r.design, 0, 'x', 'b').pages[0]!.panels), JSON.stringify(ONE().pages[0]!.panels));
  for (const [ref, words] of [['c', /no size in common/], ['a', /already/]] as const) {
    const no = addTab(ONE(), 0, 'wide', 'x', ref, sizeOf, nameOf);
    assert.ok(!no.ok && words.test(no.why));
  }
  const full = make([{ id: 'x', panel: 'a' }, { id: 'y', panel: 'c' }], [{ p: 'x', x: 0, y: 0, w: 8, h: 4 }, { p: 'y', x: 8, y: 0, w: 16, h: 12 }]);
  const tight = addTab(full, 0, 'wide', 'x', 'b', sizeOf, nameOf);
  assert.ok(!tight.ok && /No room/.test(tight.why));
});

test('an automatic shape stays automatic when the tab fits', () => {
  const same = { ...PANELS, d: panel('D', { default: [8, 4], min: [2, 2], max: [24, 12] }) };
  const d = ONE();
  const r = addTab(d, 0, 'tall', 'x', 'd', (ref) => same[ref]?.size ?? null, (ref) => ref);
  assert.ok(r.ok);
  assert.deepEqual(Object.keys(r.design.pages[0]!.forms), ['wide']);
});

test('tabs moved and removed; the last panel stays; the open one falls back to the first', () => {
  let d = make([{ id: 'x', panel: 'a', tabs: ['b', 'c'] }], []);
  d = shiftTab(d, 0, 'x', 'c', -1);
  assert.deepEqual(panelsIn(d.pages[0]!.panels[0]!), ['a', 'c', 'b']);
  d = dropTab(dropTab(d, 0, 'x', 'a'), 0, 'x', 'b');
  assert.deepEqual(d.pages[0]!.panels[0], { id: 'x', panel: 'c' });
  assert.deepEqual(dropTab(d, 0, 'x', 'c').pages[0]!.panels[0], { id: 'x', panel: 'c' });
  assert.equal(openTab(['a', 'b'], 'b'), 'b');
  assert.equal(openTab(['a', 'b'], 'gone'), 'a');
});

test('a device leaves out the tabs it is never sent, and the place only when all are', () => {
  const d = make([{ id: 'x', panel: 'a', tabs: ['b'] }, { id: 'y', panel: 'b' }], [{ p: 'x', x: 0, y: 0, w: 10, h: 5 }, { p: 'y', x: 12, y: 0, w: 10, h: 5 }]);
  assert.deepEqual(pageWithout(d.pages[0]!, (r) => r === 'a').panels, [{ id: 'x', panel: 'b' }, { id: 'y', panel: 'b' }]);
  const p = pageWithout(d.pages[0]!, (r) => r === 'b');
  assert.deepEqual([p.panels[0], p.forms.wide!.map((i) => i.p)], [{ id: 'x', panel: 'a' }, ['x']]);
});

test('a pack taken away: its tab goes, the others stay', () => {
  const d = make([{ id: 'x', panel: 'gone', tabs: ['a', 'b'] }, { id: 'y', panel: 'gone' }], []);
  const { text } = shareDesign({ ...d, pack_items: { gone: { name: 'Gone', pack: 'Pack' } } } as never, '1', Object.fromEntries(Object.entries(PANELS).map(([k, panel]) => [k, { panel }])), {}, []);
  assert.deepEqual(JSON.parse(text).layouts[0].pages[0].panels.map((x: { panel: string; tabs?: string[] }) => [x.panel, x.tabs]), [['u0', ['u1']]]);
});

test('tabs through a file: the panels travel, and their new ids are in the place', () => {
  const d = make([{ id: 'x', panel: 'a', tabs: ['builtin-speed', 'b'] }], [{ p: 'x', x: 0, y: 0, w: 10, h: 5 }]);
  const { text } = exportDesign(d, '1', (r) => PANELS[r] ?? null, () => null);
  assert.deepEqual(JSON.parse(text).layouts[0].pages[0].panels[0].tabs, ['builtin-speed', 'u1']);
  const read = readShareText(text);
  assert.ok(read.ok);
  const p = buildPreview(read.doc as never);
  assert.ok(p.ok);
  assert.deepEqual(p.preview.design!.pages[0]!.panels.length, 1);
  const got = applyImport(p.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] });
  const refs = panelsIn(got.design!.pages[0]!.panels[0]!);
  assert.deepEqual(refs.map((r) => got.panels.find((x) => x.id === r)?.panel.name ?? r), ['A', 'builtin-speed', 'B']);
});

test('a tab is marked for its own caution and warning only', () => {
  const at = 1_000_000;
  const values = (v: number): TelemetrySignals => ({ version: 1, at_ms: at, values: { 'ship.fuel.hydrogen': v } }) as never;
  const p = panel('Fuel', { default: [8, 4] }, [{ kind: 'gauge', at: [0, 0, 8, 8], signal: 'ship.fuel.hydrogen', tones: [{ tone: 'danger', below: 0.1 }, { tone: 'warn', below: 0.25 }] }, { kind: 'banner', at: [0, 10, 24, 4], items: [{ when: { signal: 'ship.fuel.hydrogen', below: 0.5 }, text: 'Look', tone: 'ok' }] }]);
  const alarm = (v: number) => tabAlarm(p, values(v), toRuleValues(values(v)));
  assert.equal(tabAlarm(p, null, {}), null);
  assert.deepEqual([alarm(0.9), alarm(0.45), alarm(0.2), alarm(0.05)], [null, null, 'warn', 'danger']);
  assert.ok(Object.keys(BUILTIN_PANELS).length > 0);
});

test('no mark for a panel that is not for this seat or activity', () => {
  const speed = [{ kind: 'readout', at: [0, 0, 24, 24], signal: 'ship.speed', tones: [{ above: 1, tone: 'danger' }] }];
  const p = { ...panel('Pilot', { default: [8, 4], min: [4, 2], max: [12, 6] }, speed), needs: { context: ['ship'], seat: ['pilot'] } } as Panel;
  const v = { version: 1, at_ms: 1, values: { 'ship.speed': 50 } } as unknown as TelemetrySignals;
  const alarm = (context: 'ship' | 'foot' | null, seat: 'pilot' | 'gunner' | null) => tabAlarm(p, v, toRuleValues(v), context, seat);
  assert.equal(alarm('ship', 'pilot'), 'danger');
  assert.equal(alarm('ship', 'gunner'), null);
  assert.equal(alarm('foot', 'pilot'), null);
  assert.equal(alarm('ship', null), 'danger', 'the seat is not known: it is shown');
  assert.equal(alarm(null, null), 'danger');
});

test("the marks around a ship count as they are drawn: one that is on is a caution", () => {
  const ship = panel('Ship', { default: [8, 4], min: [4, 2], max: [12, 6] }, [{ kind: 'ship', at: [0, 0, 24, 24], signal: 'ship.shield.faces', marks: [{ signal: 'ship.lamp.prox' }] }]);
  assert.equal((ship.elements[0] as { marks?: unknown[] }).marks?.length, 1);
  const of = (on: boolean) => ({ version: 1, at_ms: 1, values: { 'ship.lamp.prox': on } }) as unknown as TelemetrySignals;
  assert.ok(tabAlarm(ship, of(true), {}));
  assert.equal(tabAlarm(ship, of(false), {}), null);
});

test('panels counted on a device: those never sent there are none', () => {
  const d = make([{ id: 'x', panel: 'a', tabs: ['b'] }, { id: 'y', panel: 'b' }], [{ p: 'x', x: 0, y: 0, w: 10, h: 5 }, { p: 'y', x: 12, y: 0, w: 10, h: 5 }]);
  const n = (own: (r: string) => boolean) => pageLeft(d.pages[0]!, own).panels.flatMap(panelsIn).length;
  assert.deepEqual([n(() => false), n((r) => r === 'b'), n((r) => r === 'a')], [3, 1, 2]);
});

test('what an import would not take is said with the file', () => {
  const ids = Array.from({ length: 98 }, (_, i) => `panel-${i}`);
  const pages = Array.from({ length: 17 }, (_, i) => ({ id: `p${i}`, name: `P${i}`, panels: [{ id: 'x', panel: ids[i * 6], tabs: ids.slice(i * 6 + 1, i * 6 + 6) }], forms: {} }));
  const d = parseDesign({ kind: DESIGN_KIND, id: 'design-a', name: 'Big', hints: { shape: 'wide', look: 'hud' }, pages })!.design;
  const named = (words: string) => exportDesign(d, '1', (id) => ({ ...PANELS.a!, name: `Mine ${id.slice(6)}`, elements: Array.from({ length: words ? 48 : 0 }, (_, i) => ({ kind: 'text', at: [(i % 2) * 12, Math.floor(i / 2), 12, 1], text: words })) }) as Panel, () => null);
  const f = named('');
  assert.equal(f.problems?.length, 1);
  assert.match(f.problems![0]!, /98 panels .* reads 96.*Mine 96, Mine 97\.$/);
  const big = named('x'.repeat(60));
  assert.ok(Buffer.byteLength(big.text) > FILE_MAX_BYTES);
  assert.match(big.problems![1]!, /KB, and an import takes 256 KB at most/);
  assert.ok(!readShareText(big.text).ok);
  assert.equal(exportDesign(ONE(), '1', () => null, () => null).problems, undefined);
});
