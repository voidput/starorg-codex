// Parts that left the app (lib/designer/retired.ts): a panel, cockpit or overlay that still has one
// opens, saves, exports and imports without it, and everything else of it stays. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ELEMENT_KINDS, parsePanel, toStored } from '../src/lib/designer/panel.ts';
import { RETIRED_KINDS, RETIRED_PANELS } from '../src/lib/designer/retired.ts';
import { parseDesign } from '../src/lib/designer/designs.ts';
import { parseOverlay } from '../src/lib/designer/overlayDesigns.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { applyImport, buildPreview, exportPanel, readShareText } from '../src/lib/designer/share.ts';
import { elementsFor } from '../src/lib/designer/panel.ts';
import { wantedPage } from '../src/lib/designer/pageLogic.ts';
import { pickDesign } from '../src/lib/designer/viewer.ts';
import { liveDesign, LIVE_DEFAULT_DESIGN } from '../src/lib/liveRoom.ts';
import { isScreen, landingOf } from '../src/lib/nav.ts';

const plain = (v: unknown) => JSON.parse(JSON.stringify(v));
const ALL = [0, 0, 24, 24];
const text = (t: string, at = ALL) => ({ kind: 'text', at, text: t });
const doc = (elements: unknown[], more: object = {}) => ({ format: 'starorg-codex-panel', version: 1, name: 'Mine', size: { default: [8, 6], min: [4, 3], max: [24, 12] }, elements, ...more });
/** Every retired kind with the fields it had. */
const OLD = RETIRED_KINDS.map((kind, i) => ({ kind, at: [0, i * 4, 12, 4], size: 'strip', max: 5, hide_empty: true, hide_me: true, label: 'Old' }));
/** One in every place an element can be. */
const PANEL = doc(
  [text('Kept', [12, 0, 12, 4]), ...OLD, { kind: 'stack', at: [12, 4, 12, 20], cases: [{ when: { signal: 'game.in_ship', is: true }, elements: [OLD[0], text('In a ship', [12, 4, 12, 20])] }], else: [OLD[1]] }],
  { shapes: { strip: { elements: [OLD[2], text('Strip')] } } },
);

test('the list: kinds and ready-made panels the app no longer has', () => {
  for (const k of RETIRED_KINDS) assert.ok(!(ELEMENT_KINDS as readonly string[]).includes(k), k);
  for (const id of RETIRED_PANELS) assert.ok(!Object.hasOwn(BUILTIN_PANELS, id), id);
});

test('a saved panel: those parts go without a word, the rest stays, and it saves as it reads', () => {
  for (const source of ['stored', undefined] as const) {
    const r = parsePanel(plain(PANEL), source ? { source } : {});
    assert.ok(r.ok);
    assert.deepEqual(r.issues, []);
    const stored = plain(toStored(r.panel));
    assert.deepEqual(stored.elements.map((e: { kind: string }) => e.kind), ['text', 'stack']);
    assert.deepEqual(stored.elements[1].cases[0].elements, [text('In a ship', [12, 4, 12, 20])]);
    assert.deepEqual(stored.shapes.strip.elements, [text('Strip')]);
    for (const k of RETIRED_KINDS) assert.ok(!JSON.stringify(stored).includes(`"kind":"${k}"`), k);
    const again = parsePanel(stored, source ? { source } : {});
    assert.ok(again.ok);
    assert.deepEqual(again.panel, r.panel);
  }
});

test('a panel of nothing else is an empty panel, not a broken one', () => {
  const r = parsePanel(doc(OLD), { source: 'stored' });
  assert.ok(r.ok);
  assert.deepEqual([r.panel.elements, r.issues], [[], []]);
  assert.deepEqual(elementsFor(r.panel, {}), []);
});

test('a file with one imports, and exports without it', () => {
  const got = readShareText(JSON.stringify(PANEL));
  assert.ok(got.ok);
  const seen = buildPreview(got.doc);
  assert.ok(seen.ok);
  assert.deepEqual(seen.preview.unreadable, []);
  assert.deepEqual([seen.preview.panels[0]!.issues, seen.preview.panels[0]!.newer], [[], []]);
  const res = applyImport(seen.preview, { panelIds: [], lookIds: [], designIds: [], panelNames: [], lookNames: [], designNames: [] });
  assert.ok(res);
  const r = parsePanel(plain(PANEL));
  assert.ok(r.ok);
  const file = exportPanel(r.panel, '2.0.0').text;
  for (const k of RETIRED_KINDS) assert.ok(!file.includes(`"kind": "${k}"`) && !file.includes(`"kind":"${k}"`), k);
});

const [GONE, GONE2] = RETIRED_PANELS;
const COCKPIT = {
  kind: 'design',
  id: 'design-1',
  name: 'Mine',
  look: 'hud',
  pages: [
    { id: 'a', name: 'Fly', panels: [{ id: 'x', panel: 'builtin-speed' }, { id: 'y', panel: GONE }, { id: 'z', panel: GONE, tabs: [GONE2, 'builtin-hull'] }], forms: { wide: [{ p: 'x', x: 0, y: 0, w: 8, h: 4 }, { p: 'y', x: 8, y: 0, w: 8, h: 4 }, { p: 'z', x: 16, y: 0, w: 8, h: 4 }] } },
    { id: 'b', name: 'Old', panels: RETIRED_PANELS.map((panel, i) => ({ id: `p${i}`, panel })), forms: {} },
  ],
};

test('a saved cockpit: places of those panels go, a page left empty is a page, the others keep their place', () => {
  const r = parseDesign(plain(COCKPIT));
  assert.ok(r);
  assert.deepEqual(r.issues, []);
  const [a, b] = r.design.pages;
  assert.deepEqual(a!.panels.map((p) => [p.id, p.panel]), [['x', 'builtin-speed'], ['z', 'builtin-hull']]);
  assert.deepEqual(Object.values(a!.forms)[0]!.map((i) => [i.p, i.x]), [['x', 0], ['z', 16]]);
  assert.deepEqual([b!.name, b!.panels], ['Old', []]);
  const again = parseDesign(plain(r.design));
  assert.deepEqual([again?.design, again?.issues], [r.design, []]);
});

test('a saved overlay: those parts go, with the options they had; the others stay', () => {
  const rect = { x: 0.1, y: 0.1, w: 0.2, h: 0.2 };
  const r = parseOverlay({ kind: 'overlay', id: 'overlay-1', name: 'Mine', w: 1920, h: 1080, pages: [{ id: 'a', name: 'A', parts: [{ id: 'p', panel: GONE, ...rect, party: { hide_me: true } }, { id: 'q', panel: 'builtin-speed', ...rect, party: { hide_me: true } }] }, { id: 'b', name: 'B', parts: [{ id: 'p', panel: GONE2, ...rect }] }] }, 'overlay-1');
  assert.ok(r);
  assert.deepEqual(r.issues, []);
  assert.deepEqual(r.design.pages.map((p) => p.parts.map((x) => x.id)), [['q'], []]);
  assert.ok(!JSON.stringify(r.design).includes('party'));
});

test('a signal the app no longer has: its readout says so, its rule does not hold, the design stays', () => {
  const p = parsePanel(doc([{ kind: 'readout', at: [0, 0, 12, 12], signal: 'team.count' }, { ...text('Shown'), at: [0, 12, 12, 12] }, { ...text('Rule'), at: [12, 0, 12, 12], show: { signal: 'team.count', gt: 0 } }]), { source: 'stored' });
  assert.ok(p.ok);
  assert.ok(p.panel.elements.length >= 2);
  const shown = elementsFor(p.panel, {}).map((e) => (e.kind === 'text' ? e.text : e.kind));
  assert.ok(shown.includes('Shown') && !shown.includes('Rule'), shown.join());
  const d = parseDesign({ ...plain(COCKPIT), logic: { mode: 'auto', default: 'a', rules: [{ when: { signal: 'team.count', gt: 0 }, page: 'b' }] } });
  assert.ok(d);
  assert.equal(d.design.pages.length, 2);
  if (d.design.logic) assert.equal(wantedPage(d.design.logic, {}, ['a', 'b']), 'a');
});

test('a saved choice of a cockpit or page that left falls back', () => {
  assert.equal(liveDesign([], 'builtin-design-team').id, LIVE_DEFAULT_DESIGN);
  const mine = parseDesign(plain(COCKPIT))!.design;
  assert.equal(pickDesign([mine], 'builtin-design-team')?.id, mine.id);
  assert.equal(pickDesign([], 'builtin-design-team'), null);
  for (const id of ['share-gone', 'tele-gone']) assert.deepEqual([isScreen(id), landingOf(id)], [false, null]);
});
