/** What changed between two rounds of an assistant's draft (lib/designer/rounds.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDraft } from '../src/lib/contract/designDrafts.ts';
import { demoCockpitDoc } from '../src/lib/contract/mock-cockpit.ts';
import { locate, sceneOf } from '../src/lib/designer/anchors.ts';
import { BUILTIN_OVERLAYS } from '../src/lib/designer/builtins/overlays.ts';
import { applyDraft, readDraft } from '../src/lib/designer/drafts.ts';
import { designsOf, emptyLayouts, loadLayouts } from '../src/lib/designer/layouts.ts';
import { pair, roundChange, seeded, type ReadRound } from '../src/lib/designer/rounds.ts';
import { exportDesign, exportOverlay, exportPanel } from '../src/lib/designer/share.ts';
import { panelFor } from '../src/lib/designer/viewer.ts';

const l = loadLayouts({ doc: demoCockpitDoc(), state: 'ok' });
type Doc = { name: string; panels: Record<string, any>[]; layouts: Record<string, any>[]; overlays: Record<string, any>[] };
const doc = (): Doc => JSON.parse(exportDesign(designsOf(l).designs[0]!, '2.3.0', (id) => l.panels[id]?.panel ?? null, (id) => l.looks[id] ?? null).text);
const read = (document: unknown, kind: DesignDraft['kind'] = 'design'): ReadRound => {
  const r = readDraft({ id: 'draft-00000000000000aa', kind, name: 'x', created: 1, updated: 1, round: 1, restored: null, rounds: [], comments: { open: 0, seen: 0, answered: 0 }, waiting: false, replaces: null, own: {}, answered: false, document: document as never }, emptyLayouts());
  assert.ok(r.ok, JSON.stringify(r));
  return r;
};
const change = (a: unknown, b: unknown, kind: DesignDraft['kind'] = 'design') => {
  const [x, y] = [read(a, kind), read(b, kind)];
  const scene = (r: ReadRound) => sceneOf(kind, r.preview, (ref) => panelFor(ref, {}));
  return roundChange(kind, x, y, { prev: scene(x), next: scene(y) });
};

test('the same round again: nothing changed, although new ids are made each time it is read', () => {
  assert.deepEqual(change(doc(), doc()), { lines: [], marks: [] });
});

test('one part changed: one line, and that part marked', () => {
  const b = doc();
  b.panels[0]!.elements[0].label = 'Speed now';
  const c = change(doc(), b);
  assert.equal(c.lines.length, 1);
  assert.match(c.lines[0]!, /^Panel .*: changed .*Speed now/);
  assert.equal(c.marks.length, 1);
  assert.deepEqual(c.marks[0]!.part, { kind: b.panels[0]!.elements[0].kind, at: b.panels[0]!.elements[0].at });
});

test('a panel put in front renumbers the refs: only the new one is new', () => {
  const b = doc();
  const extra = structuredClone(b.panels[0]!);
  extra.name = 'Extra';
  b.panels.unshift(extra);
  const page = b.layouts[0]!.pages[0];
  for (const pg of b.layouts[0]!.pages) for (const p of pg.panels) if (/^u\d+$/.test(p.panel)) p.panel = `u${Number(p.panel.slice(1)) + 1}`;
  const first = page.panels.find((p: { panel: string }) => p.panel.startsWith('builtin-'));
  first.panel = 'u0';
  const c = change(doc(), b);
  assert.equal(c.lines.length, 1, c.lines.join('\n'));
  assert.match(c.lines[0]!, /added Extra/);
  assert.deepEqual(c.marks, [{ page: 0, panel: first.id }]);
});

test('a panel moved: it is marked as a whole', () => {
  const b = doc();
  const [shape] = Object.keys(b.layouts[0]!.pages[0].forms);
  const items = b.layouts[0]!.pages[0].forms[shape!];
  const last = items.at(-1);
  if (last.h > 1) last.h -= 1;
  else last.w -= 1;
  const c = change(doc(), b);
  assert.ok(c.lines.some((x) => x.includes('panels moved or resized')), c.lines.join('\n'));
  assert.ok(c.marks.some((m) => m.panel === last.p && !m.part));
});

test('a panel of its own, and an overlay', () => {
  const p = () => JSON.parse(exportPanel(l.panels['panel-demo0001']!.panel, '2.3.0').text);
  const b = p();
  (b.panels ? b.panels[0] : b).elements[0].label = 'Other';
  assert.equal(change(p(), b, 'panel').marks.length, 1);
  const o = () => JSON.parse(exportOverlay(BUILTIN_OVERLAYS[1]!.design, '2.3.0', () => null, () => null).text) as Doc;
  assert.deepEqual(change(o(), o(), 'overlay'), { lines: [], marks: [] });
  const q = o();
  q.overlays[0]!.pages[0].parts[0].w *= 0.5;
  const c = change(o(), q, 'overlay');
  assert.match(c.lines.join(), /parts moved or resized/);
  assert.equal(c.marks.length, 1);
});

test('pairs: by name first, then by place when neither has another', () => {
  assert.deepEqual(pair(['a', 'b'], ['a', 'b']), [0, 1]);
  assert.deepEqual(pair(['a', 'b'], ['new', 'a', 'b']), [null, 0, 1]);
  assert.deepEqual(pair(['a', 'b'], ['a', 'renamed']), [0, 1]);
  assert.deepEqual(pair(['a', 'a'], ['a', 'a']), [0, 1]);
  assert.deepEqual(pair([], ['a']), [null]);
});

test('the drawing keeps its ids from round to round', () => {
  const ids = (d: Doc) => {
    const res = applyDraft(read(d), emptyLayouts(), false, seeded('draft-00000000000000aa'));
    return [res.design!.id, ...res.panels.map((p) => p.id)];
  };
  const b = doc();
  b.panels[0]!.elements[0].label = 'Other';
  assert.deepEqual(ids(doc()), ids(b));
  assert.notEqual(seeded('a')(), seeded('b')());
});

test('a panel behind a tab: found by its name, and what changed in it is marked there', () => {
  const a = doc();
  const extra = structuredClone(a.panels[0]!);
  extra.name = 'Behind';
  a.panels.push(extra);
  const place = a.layouts[0]!.pages[0].panels[0];
  place.tabs = [`u${a.panels.length - 1}`];
  const scene = sceneOf('design', read(a).preview, (ref) => panelFor(ref, {}));
  const [first, second] = scene.pages[0]!.panels.filter((p) => p.tab?.place === place.id);
  assert.deepEqual([first!.id, first!.tab!.at, second!.id, second!.name, second!.tab!.at], [place.id, 0, `${place.id}/1`, 'Behind', 1]);
  assert.deepEqual(first!.box, second!.box);
  const at = locate({ what: 'panel', shape: scene.shape!, page: { at: 0, name: scene.pages[0]!.name }, panel: { ref: second!.ref!, name: 'Behind', box: second!.box } }, scene, scene);
  assert.equal(at?.panel, second);
  assert.deepEqual(change(a, a).marks, []);
  const b = structuredClone(a);
  b.panels.at(-1)!.elements[0].label = 'Other';
  assert.deepEqual(change(a, b).marks.map((m) => [m.page, m.panel, !!m.part]), [[0, `${place.id}/1`, true]]);
  const added = change(doc(), a);
  assert.deepEqual(added.marks.map((m) => m.panel), [`${place.id}/1`], 'a tab added is marked, its place is not');
});
