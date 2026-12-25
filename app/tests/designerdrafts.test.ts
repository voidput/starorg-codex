/** An assistant's cockpit drafts on the app's side: reading, Save as new, Replace, bringing back (lib/designer/drafts.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDraft } from '../src/lib/contract/designDrafts.ts';
import { createCockpitMock, demoCockpitDoc } from '../src/lib/contract/mock-cockpit.ts';
import { addEdit, applyDraft, bringBack, draftChanges, fingerprint, parseBefore, readDraft, replaceEdit, savedId, type DraftReading } from '../src/lib/designer/drafts.ts';
import { designPanelRefs, parseDesign, type Design } from '../src/lib/designer/designs.ts';
import { designsOf, docForSave, loadLayouts, type LayoutsParts, type LoadedLayouts } from '../src/lib/designer/layouts.ts';
import { exportDesign, exportLook, exportPanel } from '../src/lib/designer/share.ts';

type Ok = Extract<DraftReading, { ok: true }>;
type Doc = { panels: { name: string; elements: Record<string, unknown>[] }[]; looks: { name: string; colour: Record<string, string> }[]; layouts: Record<string, any>[] };

const DESIGN = 'design-demo0001';
const PANEL = 'panel-demo0001';

/** The player's layouts: a design with a panel of theirs, and with a panel and a look of a content pack. */
function mine(): LoadedLayouts {
  const doc = demoCockpitDoc();
  const d = doc.layouts[0] as unknown as Design;
  d.hints.look = 'look-pack0001';
  d.pages[1]!.panels[0]!.panel = 'panel-pack0001';
  d.pack_items = { 'look-pack0001': { pack: 'Pack', name: 'Pack look' }, 'panel-pack0001': { pack: 'Pack', name: 'Pack power' } } as never;
  return loadLayouts({ doc, state: 'ok' });
}

const design = (l: LoadedLayouts, id = DESIGN) => designsOf(l).designs.find((d) => d.id === id)!;
const shared = (l: LoadedLayouts): Doc => JSON.parse(exportDesign(design(l), '2.0.0', (id) => l.panels[id]?.panel ?? null, (id) => l.looks[id] ?? null).text);

const draft = (document: unknown, more: Partial<DesignDraft> = {}): DesignDraft => ({ id: 'draft-00000000000000aa', kind: 'design', name: 'x', created: 1, updated: 1, round: 1, replaces: null, own: {}, answered: false, document: document as never, ...more });
const change = (l: LoadedLayouts, document: unknown, own: Record<string, string> = { u0: PANEL }) => draft(document, { replaces: { id: DESIGN, rev: l.rev }, own });

function ok(r: DraftReading): Ok {
  assert.ok(r.ok, JSON.stringify(r));
  return r;
}
const after = (l: LoadedLayouts, edit: (p: LayoutsParts) => LayoutsParts): LoadedLayouts => loadLayouts({ doc: { ...docForSave({ ...l, ...edit(l) }), rev: l.rev + 1 }, state: 'ok' });

test('a design handed back unchanged changes nothing: ids, pack parts and their names stay', () => {
  const l = mine();
  const r = ok(readDraft(change(l, shared(l)), l));
  assert.deepEqual(r.preview.design!.missing, [], 'a part of a pack it had already is not "newer"');
  assert.ok(r.preview.design!.pages[1]!.panels.includes('Pack power'));
  const res = applyDraft(r, l, true);
  assert.equal(savedId(res), DESIGN);
  assert.deepEqual(draftChanges(res, l), []);
  const n = after(l, replaceEdit(res, r.over!, 'design'));
  assert.deepEqual(design(n).pack_items, design(l).pack_items);
  assert.deepEqual(design(n).pages.map((p) => p.panels.map((x) => x.panel)), design(l).pages.map((p) => p.panels.map((x) => x.panel)));
  assert.equal(design(n).hints.look, 'look-pack0001');
  assert.deepEqual(n.panels, l.panels);
});

test('the same refs in a new design are nothing the player has', () => {
  const l = mine();
  const r = ok(readDraft(draft(shared(l)), l));
  assert.deepEqual(r.preview.design!.missing, ['panel-pack0001']);
  assert.ok(r.parts.some((p) => p.what === 'unknown_panel'));
  const res = applyDraft(r, l, false);
  assert.equal(res.design!.hints.look, 'hud');
});

test('Save as new of a change adds everything beside the player\'s own', () => {
  const l = mine();
  const doc = shared(l);
  doc.panels[0]!.elements.pop();
  const r = ok(readDraft(change(l, doc), l));
  const res = applyDraft(r, l, false);
  assert.notEqual(savedId(res), DESIGN);
  assert.equal(res.design!.hints.look, 'look-pack0001', 'a copy keeps the pack\'s look too');
  const n = after(l, addEdit(res));
  assert.equal(designsOf(n).designs.length, 2);
  assert.deepEqual(design(n), design(l));
  assert.deepEqual(n.panels[PANEL], l.panels[PANEL]);
  assert.equal(n.before, null);
});

test('Replace writes over the design and its named panels, adds the others, and can be brought back after a restart', () => {
  const l = mine();
  const doc = shared(l);
  doc.layouts[0]!.name = 'Night deck';
  doc.panels[0]!.elements[0]!.label = 'Fast';
  // A panel the assistant added.
  doc.panels.push({ ...structuredClone(doc.panels[0]!), name: 'Extra' });
  doc.layouts[0]!.pages[0].panels[0].panel = 'u1';
  const r = ok(readDraft(change(l, doc), l));
  const res = applyDraft(r, l, true);
  const lines = draftChanges(res, l);
  assert.ok(lines.some((x) => x.includes('"Flight deck" becomes "Night deck"')), lines.join('\n'));
  assert.ok(lines.some((x) => /Page Flight: added Extra; took out Speed/.test(x)), lines.join('\n'));
  assert.ok(lines.some((x) => x.startsWith('Panel Landing: changed')), lines.join('\n'));

  const n = after(l, replaceEdit(res, r.over!, 'design', 1000));
  assert.equal(design(n).name, 'Night deck');
  assert.equal((n.panels[PANEL]!.panel.elements[0] as { label?: string }).label, 'Fast');
  assert.equal(Object.keys(n.panels).length, 2);

  // As the file has it: through the mock's rules (they are Rust's) and read again.
  const cockpit = createCockpitMock((c, m) => assert.fail(`${c}: ${m}`), docForSave(l));
  const saved = cockpit.handlers.cockpit_layouts_save({ req: { doc: docForSave(n), base_rev: l.rev } });
  const again = loadLayouts(JSON.parse(JSON.stringify(saved)));
  const b = parseBefore(again.before)!;
  assert.deepEqual([b.name, b.id, b.at], ['Flight deck', DESIGN, 1000]);
  const back = after(again, bringBack(b, 2000));
  assert.deepEqual(design(back), design(l));
  assert.deepEqual(back.panels, l.panels, 'the panel it added is gone again');
  // And forth: the replaced version was kept in its place.
  const b2 = parseBefore(back.before)!;
  assert.equal(b2.name, 'Night deck');
  const forth = after(back, bringBack(b2));
  assert.deepEqual([design(forth), forth.panels], [design(n), n.panels]);
});

test('a panel a Replace added stays when something else uses it by now', () => {
  const l = mine();
  const doc = shared(l);
  doc.panels.push({ ...structuredClone(doc.panels[0]!), name: 'Extra' });
  doc.layouts[0]!.pages[0].panels[0].panel = 'u1';
  const r = ok(readDraft(change(l, doc), l));
  const res = applyDraft(r, l, true);
  const extra = res.panels.find((p) => p.id !== PANEL)!.id;
  const n = after(l, (p) => {
    const q = replaceEdit(res, r.over!, 'design')(p);
    const other = parseDesign({ ...(design(l) as object), id: 'design-other', pages: [{ id: 'page-1', name: 'A', panels: [{ id: 'p1', panel: extra }], forms: {} }] })!.design;
    return { ...q, layouts: [...q.layouts, other as never] };
  });
  const back = after(n, bringBack(parseBefore(n.before)!));
  assert.ok(back.panels[extra]);
});

test('an own that names something else, twice, or nothing is not written over', () => {
  const l = mine();
  l.panels['panel-other'] = l.panels[PANEL]!;
  const doc = shared(l);
  doc.panels.push(structuredClone(doc.panels[0]!));
  for (const [own, want] of [
    [{ u0: 'panel-other' }, {}],
    [{ u0: PANEL, u1: PANEL }, { u0: PANEL }],
    [{ l0: PANEL }, {}],
    [{ u0: 'panel-gone' }, {}],
    [{ __proto__: PANEL, d0: 'design-x' }, {}],
    [{ u0: 5 }, {}],
  ] as const) {
    const r = ok(readDraft(change(l, doc, own as never), l));
    assert.deepEqual(r.over!.ids, { ...want, d0: DESIGN }, JSON.stringify(own));
  }
});

test('a change of an item that is gone can only be saved as new', () => {
  const l = mine();
  const doc = shared(l);
  const d = { ...change(l, doc), replaces: { id: 'design-gone', rev: 1 } };
  const r = ok(readDraft(d, l));
  assert.equal(r.over, null);
  assert.notEqual(savedId(applyDraft(r, l, true)), 'design-gone');
});

test('a change says when the file was saved since, and what else uses a panel it writes over', () => {
  const l = mine();
  const doc = shared(l);
  const quiet = ok(readDraft(change(l, doc), l)).over!;
  assert.deepEqual([quiet.stale, quiet.shared, quiet.newer], [false, [], false]);
  const other = { ...structuredClone(design(l)), id: 'design-two', name: 'Second' };
  l.layouts.push(other as never);
  l.overlays = { 'panel-1': { name: 'Stream', panel: PANEL, look: 'hud', w: 480, h: 360, crime_stat: false } };
  const r = ok(readDraft({ ...change(l, doc), replaces: { id: DESIGN, rev: 0 } }, l)).over!;
  assert.equal(r.stale, true);
  assert.deepEqual(r.shared, [{ name: 'Landing', by: ['Second', 'Stream (panel overlay)'] }]);
  // Its fingerprint changes with the design and with each of its panels.
  const f = fingerprint(l, r);
  design(l);
  const p = structuredClone(l);
  p.panels[PANEL]!.panel.name = 'Other';
  assert.notEqual(fingerprint(p, r), f);
  assert.equal(fingerprint(structuredClone(l), r), f);
});

test('a panel with parts of a newer version is not replaced', () => {
  const l = mine();
  const doc = docForSave(l);
  (doc.panels[PANEL] as any).elements[0] = { kind: 'hologram', at: [0, 0, 12, 9], depth: 3 };
  const n = loadLayouts({ doc, state: 'ok' });
  assert.equal(ok(readDraft(change(n, shared(l)), n)).over!.newer, true);
});

test('panels and looks alone: replaced in place, their changes in words', () => {
  const l = mine();
  const p = JSON.parse(exportPanel(l.panels[PANEL]!.panel, '2.0.0').text);
  p.panels[0].elements.push({ kind: 'button', at: [0, 0, 1, 1], action: 'v_self_destruct', label: 'Lights' });
  p.panels[0].elements[3].action = 'v_invoke_ping';
  p.panels[0].elements.splice(0, 1);
  const pd = draft(p, { kind: 'panel', replaces: { id: PANEL, rev: 1 } });
  const r = ok(readDraft(pd, l));
  assert.ok(r.parts.some((x) => x.what === 'dangerous_removed'));
  const res = applyDraft(r, l, true);
  assert.equal(savedId(res), PANEL);
  const [line] = draftChanges(res, l);
  assert.match(line!, /took out/);
  assert.match(line!, /now presses/);
  assert.match(line!, /no longer presses/);
  // Kept by hand: it is among the buttons, marked.
  const kept = ok(readDraft(pd, l, { keepDangerous: true }));
  assert.ok(kept.preview.panels[0]!.buttons.some((b) => b.dangerous && b.relabelled) || kept.preview.panels[0]!.issues.length > 0);

  const k = JSON.parse(exportLook(l.looks['look-demo0001']!, '2.0.0').text);
  k.looks[0].colour.accent = '#40c0ff';
  const lr = ok(readDraft(draft(k, { kind: 'look', replaces: { id: 'look-demo0001', rev: 1 } }), l));
  const lres = applyDraft(lr, l, true);
  assert.deepEqual(draftChanges(lres, l), ['Night shift: other colours']);
  const n = after(l, replaceEdit(lres, lr.over!, 'look'));
  assert.equal(n.looks['look-demo0001']!.colour.accent, '#40c0ff');
  const back = after(n, bringBack(parseBefore(n.before)!));
  assert.deepEqual(back.looks, l.looks);
});

test('a document that cannot be read says why', () => {
  const l = mine();
  for (const bad of [{}, { format: 'x' }, { format: 'starorg-codex-layout', version: 9, kind: 'mfd' }]) assert.equal(readDraft(draft(bad), l).ok, false);
});

test('a damaged version before is not offered', () => {
  const l = mine();
  const r = ok(readDraft(change(l, shared(l)), l));
  const n = after(l, replaceEdit(applyDraft(r, l, true), r.over!, 'design'));
  assert.ok(parseBefore(n.before));
  for (const bad of [null, {}, { ...n.before, id: '../x' }, { ...n.before, design: null }, { ...n.before, panels: { [PANEL]: { format: 'x' } } }, { ...n.before, at: 'x' }, { ...n.before, at: 1e99 }]) assert.equal(parseBefore(bad as never), null);
});

test('designPanelRefs of the saved design point only at saved, built-in or pack items', () => {
  const l = mine();
  const r = ok(readDraft(change(l, shared(l)), l));
  const res = applyDraft(r, l, false);
  for (const ref of designPanelRefs(res.design!)) assert.ok(ref.startsWith('builtin-') || ref === 'panel-pack0001' || res.panels.some((p) => p.id === ref), ref);
});
