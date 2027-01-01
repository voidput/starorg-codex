/** An assistant's cockpit drafts on the app's side: reading, Save as new, Replace, bringing back (lib/designer/drafts.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDraft } from '../src/lib/contract/designDrafts.ts';
import { createCockpitMock, demoCockpitDoc } from '../src/lib/contract/mock-cockpit.ts';
import { addEdit, applyDraft, bringBack, bringBackShared, bringBackWords, draftChanges, droppedBefore, fingerprint, keepsBefore, parseBefore, readDraft, replaceEdit, roomForOverlay, savedId, type DraftReading } from '../src/lib/designer/drafts.ts';
import { designPanelRefs, parseDesign, type Design } from '../src/lib/designer/designs.ts';
import { designsOf, docForSave, dropDesign, dropOverlayDesign, dropPanel, loadLayouts, putDesign, putOverlayDesign, putPanel, type LayoutsParts, type LoadedLayouts } from '../src/lib/designer/layouts.ts';
import { MAX_OVERLAYS, OVERLAY_SLOTS, blankOverlay, type OverlayDesign } from '../src/lib/designer/overlayDesigns.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { exportDesign, exportLook, exportOverlay, exportPanel } from '../src/lib/designer/share.ts';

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
    [JSON.parse(`{"__proto__":"${PANEL}","d0":"design-x"}`), {}],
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
  p.panels[0].elements.push({ kind: 'app_switch', at: [0, 0, 1, 1], switch: 'plugin_bridge' });
  const pd = draft(p, { kind: 'panel', replaces: { id: PANEL, rev: 1 } });
  const r = ok(readDraft(pd, l));
  assert.ok(r.parts.some((x) => x.what === 'dangerous_removed'));
  const res = applyDraft(r, l, true);
  assert.equal(savedId(res), PANEL);
  const [line] = draftChanges(res, l);
  assert.match(line!, /took out/);
  assert.match(line!, /now turns on and off Telemetry bridge/);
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
  for (const bad of [null, {}, { ...n.before, id: '../x' }, { ...n.before, design: undefined }, { ...n.before, design: null, panels: { [PANEL]: null } }, { ...n.before, design: null, name: '' }, { ...n.before, panels: { [PANEL]: { format: 'x' } } }, { ...n.before, at: 'x' }, { ...n.before, at: 1e99 }]) assert.equal(parseBefore(bad as never), null);
});

test('designPanelRefs of the saved design point only at saved, built-in or pack items', () => {
  const l = mine();
  const r = ok(readDraft(change(l, shared(l)), l));
  const res = applyDraft(r, l, false);
  for (const ref of designPanelRefs(res.design!)) assert.ok(ref.startsWith('builtin-') || ref === 'panel-pack0001' || res.panels.some((p) => p.id === ref), ref);
});

// ---- The kept version -------------------------------------------------------------------------------

type Edit = (doc: Doc) => void;
/** The ref a shared copy of the demo design has for a panel of the player's. */
const refOf = (l: LoadedLayouts, name: string) => `u${shared(l).panels.findIndex((p) => p.name === name)}`;
/** A draft of a change of the demo design, replaced as the card does it. */
function replaced(l: LoadedLayouts, edit: Edit, own: Record<string, string> = { u0: PANEL }, at = 1000): LoadedLayouts {
  const doc = shared(l);
  edit(doc);
  const r = ok(readDraft(change(l, doc, own), l));
  return after(l, replaceEdit(applyDraft(r, l, true), r.over!, 'design', at));
}
const speedLabel = (l: LoadedLayouts) => (l.panels[PANEL]!.panel.elements[0] as { label?: string }).label;
/** The player edits their panel in the Designer. */
const relabel = (l: LoadedLayouts, label: string) =>
  after(l, (p) => {
    const x = structuredClone(l.panels[PANEL]!.panel);
    (x.elements[0] as { label?: string }).label = label;
    return putPanel(p, PANEL, x);
  });
/** As Rust keeps it: the same rules in the mock. */
const through = (from: LoadedLayouts, to: LoadedLayouts): LoadedLayouts => {
  const cockpit = createCockpitMock((c, m) => assert.fail(`${c}: ${m}`), docForSave(from));
  return loadLayouts(JSON.parse(JSON.stringify(cockpit.handlers.cockpit_layouts_save({ req: { doc: docForSave(to), base_rev: from.rev } }))));
};

test('bringing back a deleted design keeps the panel edited since, and that can be brought back too', () => {
  const l = mine();
  const n = replaced(l, (d) => (d.panels[0]!.elements[0]!.label = 'Fast'));
  const edited = relabel(after(n, (p) => dropDesign(p, DESIGN)), 'Mine since');
  const b = parseBefore(edited.before)!;
  assert.match(bringBackWords(b, edited).done, /deleted/);
  const back = through(edited, after(edited, bringBack(b, 2000)));
  assert.deepEqual([design(back).name, speedLabel(back)], ['Flight deck', 'Speed']);
  const b2 = parseBefore(back.before);
  assert.ok(b2, 'the panel edited since is kept');
  assert.deepEqual([b2.kind, b2.design, b2.name], ['design', null, 'Flight deck']);
  const again = after(back, bringBack(b2, 3000));
  assert.equal(designsOf(again).designs.length, 0, 'the design goes again');
  assert.equal(speedLabel(again), 'Mine since');
  const b3 = parseBefore(again.before)!;
  assert.deepEqual(design(after(again, bringBack(b3))), design(l), 'and forth');
});

test('nothing is kept only when there was nothing', () => {
  const l = mine();
  const n = replaced(l, (d) => (d.panels[0]!.elements[0]!.label = 'Fast'));
  const none = after(n, (p) => dropPanel(dropDesign(p, DESIGN), PANEL));
  const b = parseBefore(none.before)!;
  assert.match(bringBackWords(b, none).done, /nothing else to keep/);
  const back = after(none, bringBack(b));
  assert.deepEqual([design(back), back.panels, back.before], [design(l), l.panels, null]);
  // Only its panel deleted: the design as it is now is kept.
  const half = after(n, (p) => dropPanel(p, PANEL));
  assert.ok(parseBefore(after(half, bringBack(parseBefore(half.before)!)).before));
});

test('a draft cannot name a panel of the player\'s or of a pack that it does not carry', () => {
  const l = mine();
  l.panels['panel-other'] = { ...l.panels[PANEL]!, panel: { ...l.panels[PANEL]!.panel, name: 'Eject' } };
  const packs = { 'panel-pack0002': { panel: l.panels[PANEL]!.panel } };
  for (const ref of ['panel-other', 'panel-pack0002', 'u7']) {
    const doc = shared(l);
    doc.layouts[0]!.pages[0].panels[0].panel = ref;
    doc.layouts[0]!.pages[1].panels[1].panel = ref;
    for (const [d, replace] of [[draft(doc), false], [change(l, doc), false], [change(l, doc), true]] as const) {
      const r = ok(readDraft(d, l, { panels: packs }));
      assert.ok(r.preview.design!.missing.includes(ref), 'the card says it is not there');
      const res = applyDraft(r, l, replace);
      const refs = designPanelRefs(res.design!);
      assert.ok(!refs.includes(ref), `${ref} is used after saving`);
      const there = { ...packs, ...l.panels };
      for (const x of refs) assert.ok(x.startsWith('builtin-') || res.panels.some((p) => p.id === x) || (d.replaces && designPanelRefs(design(l)).includes(x)) || !Object.hasOwn(there, x), x);
      assert.equal(new Set(refs.filter((x) => !Object.hasOwn(there, x) && !x.startsWith('builtin-') && !res.panels.some((p) => p.id === x) && x !== 'panel-pack0001')).size, d.replaces ? 1 : 2);
    }
  }
  // A look of the player's by its id: the default look instead.
  const doc = shared(l);
  doc.layouts[0]!.hints.look = 'look-demo0001';
  doc.layouts[0]!.pages[0].look = 'look-demo0001';
  for (const d of [draft(doc), change(l, doc)]) {
    const res = applyDraft(ok(readDraft(d, l)), l, false);
    assert.deepEqual([res.design!.hints.look, res.design!.pages[0]!.look], ['hud', 'hud']);
  }
});

test('a second Replace of what the assistant wrote keeps the player\'s own version', () => {
  const l = mine();
  l.panels['panel-second'] = { ...l.panels[PANEL]!, panel: { ...l.panels[PANEL]!.panel, name: 'Second' } };
  const d0 = structuredClone(design(l));
  d0.pages[0]!.panels[1]!.panel = 'panel-second';
  l.layouts = [d0 as never];
  const start = structuredClone(l);
  // The first one leaves the second panel out of its file: the design names it by its own id.
  const n1 = through(
    l,
    replaced(
      l,
      (d) => {
        const at = d.panels.findIndex((p) => p.name === 'Second');
        d.panels.find((p) => p.name === 'Landing')!.elements[0]!.label = 'One';
        for (const pg of d.layouts[0]!.pages) for (const x of pg.panels) if (x.panel === `u${at}`) x.panel = 'panel-second';
        d.panels[at] = { ...structuredClone(d.panels[at]!), name: 'Unused' };
      },
      { [refOf(l, 'Landing')]: PANEL },
    ),
  );
  assert.ok(!Object.hasOwn(parseBefore(n1.before)!.panels, 'panel-second'));
  // The second one also writes over a panel the first left alone, and adds one.
  const doc = shared(n1);
  doc.panels.find((p) => p.name === 'Second')!.elements[0]!.label = 'Two';
  doc.panels.push({ ...structuredClone(doc.panels[0]!), name: 'Extra' });
  doc.layouts[0]!.pages[1].panels[0].panel = `u${doc.panels.length - 1}`;
  doc.layouts[0]!.name = 'Third deck';
  const r = ok(readDraft(change(n1, doc, { [refOf(n1, 'Second')]: 'panel-second' }), n1));
  assert.equal(keepsBefore(n1, r.over!, 'design'), true);
  assert.equal(droppedBefore(n1, r.over!, 'design'), null);
  const n2 = through(n1, after(n1, replaceEdit(applyDraft(r, n1, true), r.over!, 'design', 5000)));
  const b = parseBefore(n2.before)!;
  assert.deepEqual([b.name, b.at], ['Flight deck', 1000]);
  const back = after(n2, bringBack(b));
  assert.deepEqual(design(back), design(start));
  assert.deepEqual({ ...back.panels }, start.panels, 'both panels as the player had them, the added one gone');
  // Bring it forth, and a third Replace still knows whose is whose.
  const forth = after(back, bringBack(parseBefore(back.before)!));
  assert.deepEqual(forth.panels, n2.panels);
  const r3 = ok(readDraft(change(forth, shared(forth), {}), forth));
  assert.equal(keepsBefore(forth, r3.over!, 'design'), true);
  // While the player's own is back in place, it is what a Replace writes over.
  const r4 = ok(readDraft(change(back, shared(back), {}), back));
  assert.equal(keepsBefore(back, r4.over!, 'design'), false);
  assert.equal(droppedBefore(back, r4.over!, 'design')!.name, 'Third deck');
});

test('a Replace over the player\'s own edit, or of another item, takes a new version and says what it drops', () => {
  const l = mine();
  const n = replaced(l, (d) => (d.panels[0]!.elements[0]!.label = 'One'));
  const edited = relabel(n, 'Mine since');
  const r = ok(readDraft(change(edited, shared(edited)), edited));
  assert.equal(keepsBefore(edited, r.over!, 'design'), false);
  assert.deepEqual(droppedBefore(edited, r.over!, 'design'), { name: 'Flight deck', at: 1000 });
  const doc = shared(edited);
  doc.panels[0]!.elements[0]!.label = 'Two';
  const r2 = ok(readDraft(change(edited, doc), edited));
  const n2 = after(edited, replaceEdit(applyDraft(r2, edited, true), r2.over!, 'design', 5000));
  const back = after(n2, bringBack(parseBefore(n2.before)!));
  assert.equal(speedLabel(back), 'Mine since');
  // An edit made between two swaps is the player's as well.
  const swapped = after(back, bringBack(parseBefore(back.before)!));
  assert.equal(speedLabel(swapped), 'Two');
  const e0 = after(edited, bringBack(parseBefore(edited.before)!));
  const e1 = after(e0, bringBack(parseBefore(e0.before)!));
  assert.equal(speedLabel(e1), 'Mine since');
  const r5 = ok(readDraft(change(e1, shared(e1)), e1));
  assert.equal(keepsBefore(e1, r5.over!, 'design'), false);
  // Another item: its own panel alone.
  const p = JSON.parse(exportPanel(n.panels[PANEL]!.panel, '2.0.0').text);
  const r3 = ok(readDraft(draft(p, { kind: 'panel', replaces: { id: PANEL, rev: n.rev } }), n));
  assert.equal(droppedBefore(n, r3.over!, 'panel')!.name, 'Flight deck');
  assert.equal(droppedBefore(l, r3.over!, 'panel'), null, 'nothing kept, nothing dropped');
});

test('what the last Replace wrote is known again for every ready-made panel', () => {
  const l = mine();
  for (const [id, panel] of Object.entries(BUILTIN_PANELS)) {
    const m = after(l, (p) => putPanel(p, 'panel-x', structuredClone(panel)));
    const d = draft(JSON.parse(exportPanel(m.panels['panel-x']!.panel, '2.0.0').text), { kind: 'panel', replaces: { id: 'panel-x', rev: m.rev } });
    const r = ok(readDraft(d, m));
    const n = through(m, after(m, replaceEdit(applyDraft(r, m, true), r.over!, 'panel')));
    assert.equal(keepsBefore(n, r.over!, 'panel'), true, id);
  }
});

test('bringing back says which other designs use a panel it writes over', () => {
  const l = mine();
  const n0 = replaced(l, (d) => (d.panels[0]!.elements[0]!.label = 'Fast'));
  const n = after(n0, (p) => putDesign(p, { ...structuredClone(design(n0)), id: 'design-two', name: 'Second' }));
  assert.deepEqual(bringBackShared(parseBefore(n.before)!, n), [{ name: 'Landing', by: ['Second'] }]);
  const same = after(n, (p) => putPanel(p, PANEL, l.panels[PANEL]!.panel));
  assert.deepEqual(bringBackShared(parseBefore(same.before)!, same), [], 'it is the same already');
});

const over = (more: Partial<OverlayDesign> = {}): OverlayDesign => ({
  ...blankOverlay('overlay-2', 'My stream'),
  crime_stat: true,
  sound: false,
  pages: [{ id: 'page-1', name: 'Flight', parts: [{ id: 'part', panel: PANEL, x: 0.05, y: 0.05, w: 0.2, h: 0.2, effect: 'fade' }, { id: 'alerts', alerts: true, x: 0.7, y: 0.7, w: 0.2, h: 0.2, effect: 'fade' }] }],
  ...more,
});
/** The demo layouts with a stream overlay that uses the player's own panel. */
const withOverlay = () => after(mine(), (p) => putOverlayDesign(p, 'overlay-2', over()));
const sharedOverlay = (l: LoadedLayouts) => JSON.parse(exportOverlay(l.overlayDesigns['overlay-2']!, '2.1.0', (id) => l.panels[id]?.panel ?? null, (id) => l.looks[id] ?? null).text) as { panels: { elements: Record<string, unknown>[] }[]; overlays: Record<string, any>[] };
const overlayChange = (l: LoadedLayouts, document: unknown): DesignDraft => draft(document, { kind: 'overlay', replaces: { id: 'overlay-2', rev: l.rev }, own: { u0: PANEL } });

test('a stream overlay handed back unchanged changes nothing; its switches stay the player\'s', () => {
  const l = withOverlay();
  const doc = sharedOverlay(l);
  assert.ok(!('crime_stat' in doc.overlays[0]!));
  doc.overlays[0]!.sound = true;
  const r = ok(readDraft(overlayChange(l, doc), l));
  const res = applyDraft(r, l, true);
  assert.equal(savedId(res), 'overlay-2');
  assert.deepEqual([res.overlay!.crime_stat, res.overlay!.sound], [true, false]);
  assert.deepEqual(draftChanges(res, l), []);
  const n = after(l, replaceEdit(res, r.over!, 'overlay'));
  assert.deepEqual(n.overlayDesigns, l.overlayDesigns);
  assert.deepEqual(n.panels, l.panels);
  assert.ok(r.over!.shared.some((s) => s.by.length), 'the panel is used by the demo design too');
});

test('a changed overlay in words, replaced, brought back after a restart, also when it was deleted', () => {
  const l = withOverlay();
  const doc = sharedOverlay(l);
  const d = doc.overlays[0]!;
  d.name = 'Quiet stream';
  d.w = 2560;
  d.h = 1440;
  d.look = 'ops';
  d.pages[0].parts[1].x = 0.1;
  d.pages[0].parts[1].show = { signal: 'game.in_ship', is: true };
  d.pages[0].parts.push({ id: 'new', panel: 'builtin-speed', x: 0, y: 0, w: 0.1, h: 0.1, effect: 'fade' });
  d.pages.push({ id: 'b', name: 'Foot', parts: [] });
  const r = ok(readDraft(overlayChange(l, doc), l));
  const res = applyDraft(r, l, true);
  assert.deepEqual(draftChanges(res, l), [
    'Name: "My stream" becomes "Quiet stream"',
    'Size: 1920 x 1080 becomes 2560 x 1440',
    'Look: HUD becomes Operations',
    'Page Flight: added Speed; parts moved or resized; parts show at other times',
    'New page Foot: empty',
  ]);
  const print = fingerprint(l, r.over!);
  const n = after(l, replaceEdit(res, r.over!, 'overlay'));
  assert.notEqual(fingerprint(n, r.over!), print);
  assert.equal(n.overlayDesigns['overlay-2']!.name, 'Quiet stream');
  assert.ok(keepsBefore(n, r.over!, 'overlay'));
  const b = parseBefore(n.before)!;
  assert.deepEqual([b.kind, b.name, b.overlay!.crime_stat], ['overlay', 'My stream', true]);
  assert.deepEqual(after(n, bringBack(b)).overlayDesigns, l.overlayDesigns);
  const gone = after(n, (p) => dropOverlayDesign(p, 'overlay-2'));
  assert.deepEqual(after(gone, bringBack(parseBefore(gone.before)!)).overlayDesigns, l.overlayDesigns);
  assert.match(bringBackWords(b, after(gone, (p) => putOverlayDesign(p, 'overlay-2', over({ name: 'Other' })))).line, /Other is at its address in OBS now/);
  assert.equal(parseBefore({ ...n.before, overlay: 3 } as never), null);
  assert.equal(parseBefore({ ...n.before, id: 'design-1' } as never), null);
});

test('a new overlay goes to a free place with both switches off; a panel it does not carry is nobody\'s', () => {
  const l = withOverlay();
  const doc = sharedOverlay(l);
  Object.assign(doc.overlays[0]!, { crime_stat: true, sound: true });
  doc.overlays[0]!.pages[0].parts[0].panel = 'panel-pack0001';
  const res = applyDraft(ok(readDraft(draft(doc, { kind: 'overlay' }), l)), l, false);
  assert.equal(savedId(res), 'overlay-1');
  assert.deepEqual([res.overlay!.crime_stat, res.overlay!.sound], [false, false]);
  assert.match(res.overlay!.pages[0]!.parts[0]!.panel!, /^gone-/);
  const n = after(l, addEdit(res));
  assert.equal(n.overlayDesigns['overlay-1']!.name, 'My stream (imported)');
  assert.deepEqual(n.overlayDesigns['overlay-2'], l.overlayDesigns['overlay-2']);
  const full = after(l, (p) => OVERLAY_SLOTS.reduce((q, s) => putOverlayDesign(q, s, over({ id: s })), p));
  assert.equal(Object.keys(full.overlayDesigns).length, MAX_OVERLAYS);
  assert.equal(roomForOverlay(full), null);
  assert.deepEqual(after(full, addEdit(applyDraft(ok(readDraft(draft(doc, { kind: 'overlay' }), full)), full, false))).overlayDesigns, full.overlayDesigns, 'with no room nothing is written over');
});
