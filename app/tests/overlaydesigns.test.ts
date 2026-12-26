// Overlay designs (lib/designer/overlayDesigns.ts): the cases shared with Rust, the document in
// the layouts file, editing, snapping and another canvas size.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  MAX_OVERLAY_PAGES, MAX_PARTS, OVERLAY_SLOTS, addOverlayPage, addPart, blankOverlay, canvasOf, duplicateOverlayPage, fitRect, forSize, freeOverlaySlot, fromSource, moveOverlayPage, orderPart, overlayLookRefs, overlayPanelRefs, parseOverlay,
  patchPart, playsSound, removeOverlayPage, removePart, renameRefs, safePx, slideFrom, snapMove, snapResize, type OverlayDesign,
} from '../src/lib/designer/overlayDesigns.ts';
import { monitorCanvases } from '../src/lib/designer/monitorCanvases.ts';
import { addOffer, panelOffers, placePart, takeOffPart } from '../src/lib/designer/overlayEdit.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { docForSave, dropOverlayDesign, loadLayouts, putOverlayDesign } from '../src/lib/designer/layouts.ts';
import { builtinLogic, followStep, parseLogic, startFollow } from '../src/lib/designer/pageLogic.ts';
import { ruleValue } from '../src/lib/designer/values.ts';

const fx = JSON.parse(readFileSync(new URL('../../fixtures/overlay-design.json', import.meta.url), 'utf8'));
const plain = (v: unknown) => JSON.parse(JSON.stringify(v));

test('a saved design reads as in Rust, and reads the same once more', () => {
  for (const c of fx.read) {
    const r = parseOverlay(c.input, 'overlay-1');
    assert.ok(r, c.name);
    assert.deepEqual(plain(r.design), { kind: 'overlay', ...c.read }, c.name);
    const again = parseOverlay(plain(r.design), 'overlay-1');
    assert.deepEqual(again?.design, r.design, c.name);
    assert.deepEqual(again?.issues, [], c.name);
  }
  for (const v of fx.not_a_design) assert.equal(parseOverlay(v), null);
});

test('a canvas for each monitor, the main one first, in its own pixels or its shape', () => {
  const m = (name: string | null, w: number, h: number, primary = false) => ({ name, x: 0, y: 0, width: w * 2, height: h * 2, scale: 2, primary, pixel_width: w, pixel_height: h });
  const list = [m('TALL', 1440, 2560), m('WIDE', 5120, 2160, true), m('TALL', 1440, 2560), m(null, 2560, 720)];
  assert.deepEqual(monitorCanvases(list), [
    { w: 5120, h: 2160, label: 'WIDE (5120 x 2160, main)' },
    { w: 1440, h: 2560, label: 'TALL (1440 x 2560)' },
    { w: 2560, h: 720, label: 'Monitor 4 (2560 x 720)' },
  ]);
  assert.deepEqual(monitorCanvases([list[1]!]), [{ w: 5120, h: 2160, label: 'This monitor (5120 x 2160)' }]);
  assert.deepEqual(monitorCanvases([]), []);
  assert.deepEqual(canvasOf(11520, 2160), { w: 7680, h: 1440 }, 'the same shape');
  assert.deepEqual(canvasOf(160, 90), { w: 320, h: 180 });
  // What it gives is read back as it was written.
  const d = parseOverlay({ ...plain(blankOverlay('overlay-1')), w: 5120, h: 2160 })!.design;
  assert.deepEqual([d.w, d.h], [5120, 2160]);
});

test('a rule reads a served value as in Rust', () => {
  for (const c of fx.rule_values) assert.deepEqual(ruleValue(c.wire) ?? null, c.reads, JSON.stringify(c.wire));
});

test('page logic steps as in Rust', () => {
  for (const c of fx.follow) {
    const logic = parseLogic(c.logic, c.pages)!.logic;
    let s = startFollow(c.pages[0]);
    for (const step of c.steps) {
      s = followStep(s, logic, step.values, c.pages, step.t);
      assert.equal(s.shown, step.shown, `${c.name} at ${step.t}`);
    }
  }
});

test('the layouts file keeps designs, and what this build cannot read as it came', () => {
  const later = { kind: 'overlay-2030', x: 1 };
  const doc = { v: 1, rev: 4, panels: {}, looks: {}, layouts: [], overlay_designs: { 'overlay-2': plain(blankOverlay('x', 'Mine')), 'overlay-5': later, 'overlay-9': {}, elsewhere: {} } };
  const l = loadLayouts({ doc, state: 'ok' } as never);
  assert.equal(l.overlayDesigns['overlay-2']?.id, 'overlay-2', 'its slot is its id');
  assert.equal(freeOverlaySlot(l.overlayDesigns, l.unread.overlayDesigns), 'overlay-1');
  const next = putOverlayDesign(l, 'overlay-1', blankOverlay('y', 'Second'));
  const saved = docForSave({ ...next, rev: 4 });
  assert.deepEqual(Object.keys(saved.overlay_designs!).sort(), ['overlay-1', 'overlay-2', 'overlay-5']);
  assert.deepEqual(saved.overlay_designs!['overlay-5'], later);
  assert.equal(docForSave({ ...dropOverlayDesign(next, 'overlay-1'), rev: 4 }).overlay_designs!['overlay-1'], undefined);
  assert.equal(docForSave(loadLayouts(null)).overlay_designs, undefined, 'no designs, no field');
  assert.equal(freeOverlaySlot(Object.fromEntries(OVERLAY_SLOTS.map((s) => [s, blankOverlay(s)]))), null);
});

const with2 = (): OverlayDesign => {
  const a = addPart(blankOverlay('o'), 0, { panel: 'builtin-speed', cells: [6, 4] })!;
  return addPart(a.design, 0, { panel: 'builtin-g', cells: [5, 4] })!.design;
};

test('parts: placed apart, ordered, changed, taken off, twelve at most, alerts once', () => {
  const d = with2();
  const [a, b] = d.pages[0]!.parts;
  assert.ok(a!.x + a!.w <= b!.x + 1e-9 || b!.x + b!.w <= a!.x || a!.y + a!.h <= b!.y + 1e-9, 'not on top of each other');
  assert.deepEqual(orderPart(d, 0, a!.id, 1).pages[0]!.parts.map((p) => p.id), [b!.id, a!.id]);
  assert.equal(orderPart(d, 0, a!.id, -1).pages[0]!.parts[0]!.id, a!.id);
  const shown = patchPart(d, 0, a!.id, { show: { signal: 'game.in_ship', is: true }, x: 5, effect: 'slide' });
  assert.equal(shown.pages[0]!.parts[0]!.x + shown.pages[0]!.parts[0]!.w, 1);
  assert.equal('show' in patchPart(shown, 0, a!.id, { show: undefined }).pages[0]!.parts[0]!, false);
  assert.equal(removePart(d, 0, a!.id).pages[0]!.parts.length, 1);
  const al = addPart({ ...d, sound: true }, 0, 'alerts')!;
  assert.equal(addPart(al.design, 0, 'alerts'), null);
  assert.equal(playsSound(al.design), true);
  assert.equal(playsSound({ ...d, sound: true }), false, 'no alerts, no sound');
  let full = blankOverlay('o');
  for (let i = 0; i < MAX_PARTS; i++) full = addPart(full, 0, { panel: 'builtin-g', cells: [5, 4] }, { x: 0.5, y: 0.5 })!.design;
  assert.equal(addPart(full, 0, { panel: 'builtin-g', cells: [5, 4] }), null);
  assert.deepEqual(parseOverlay(plain(full), 'o')!.issues, []);
});

test('pages: added, copied, moved, removed with the rules that name them', () => {
  let d = addOverlayPage(blankOverlay('o'));
  d = { ...d, logic: { ...builtinLogic(d.pages[1]!.id) } };
  d = duplicateOverlayPage(d, 0);
  assert.deepEqual(d.pages.map((p) => p.id), ['page-1', 'page-3', 'page-2']);
  assert.deepEqual(moveOverlayPage(d, 0, 1).pages.map((p) => p.id), ['page-3', 'page-1', 'page-2']);
  const gone = removeOverlayPage(d, 2);
  assert.deepEqual([gone.logic!.rules.length, gone.logic!.default], [0, null]);
  for (let i = 0; i < 20; i++) d = addOverlayPage(d);
  assert.equal(d.pages.length, MAX_OVERLAY_PAGES);
  assert.equal(removeOverlayPage(blankOverlay('o'), 0).pages.length, 1);
});

test('snapping: edges, centre, the safe margin and other parts; none past the reach', () => {
  const d = { w: 1920, h: 1080 };
  const r = { x: 4 / 1920, y: 0.3, w: 0.2, h: 0.1 };
  assert.deepEqual(snapMove(d, r, [], 8), { rect: { ...r, x: 0 }, guides: { x: 0, y: null } });
  assert.equal(snapMove(d, r, [], 0).rect.x, 0.00208, 'off');
  assert.equal(snapMove(d, { ...r, x: 0.401 }, [], 8).guides.x, 0.5, 'its middle on the middle');
  const m = safePx(d) / 1080;
  assert.equal(snapMove(d, { ...r, y: m + 0.002 }, [], 8).guides.y, m);
  const other = { x: 0.5, y: 0.6, w: 0.3, h: 0.2 };
  assert.equal(snapMove(d, { ...r, x: 0.8 + 0.001 }, [other], 8).rect.x, 0.8, 'beside another part');
  const s = snapResize(d, other, { x: 'right', y: null }, 0.198, 0, [], 8);
  assert.deepEqual([s.rect.x + s.rect.w, s.guides.x, s.rect.y], [1, 1, 0.6]);
  const l = snapResize(d, other, { x: 'left', y: 'top' }, 0.9, -2, [], 8).rect;
  assert.deepEqual(l, { x: 0.79, y: 0, w: 0.01, h: 0.8 }, 'never inside out, never off the canvas');
});

test('another canvas size: the same proportions move nothing; else corners and the middle stay', () => {
  let d = blankOverlay('o');
  d = { ...d, pages: [{ ...d.pages[0]!, parts: [
    { id: 'corner', panel: 'builtin-g', x: 0.8, y: 0.8, w: 0.2, h: 0.2, effect: 'fade' },
    { id: 'middle', panel: 'builtin-g', x: 0.4, y: 0.4, w: 0.2, h: 0.2, effect: 'fade' },
    { id: 'strip', panel: 'builtin-g', x: 0, y: 0, w: 1, h: 0.1, effect: 'fade' },
  ] }] };
  assert.deepEqual(forSize(d, 2560, 1440).pages, d.pages);
  const up = forSize(d, 1080, 1920);
  const [c, m, s] = up.pages[0]!.parts;
  assert.ok(Math.abs(c!.x + c!.w - 1) < 1e-4 && Math.abs(c!.y + c!.h - 1) < 1e-4);
  assert.ok(Math.abs(m!.x + m!.w / 2 - 0.5) < 1e-4);
  assert.ok(Math.abs((c!.w * 1080) / (c!.h * 1920) - 384 / 216) < 0.01, 'its own proportions');
  assert.deepEqual([s!.x, s!.w], [0, 1]);
  assert.deepEqual(parseOverlay(plain(up), 'o')!.issues, []);
});

test('from a panel overlay; references; sliding from the nearest edge', () => {
  const d = fromSource('overlay-1', { name: 'Speed', panel: 'panel-a', look: 'look-a', w: 480, h: 270, crime_stat: true });
  assert.deepEqual([d.pages[0]!.parts[0]!.w, d.pages[0]!.parts[0]!.h, d.crime_stat, d.look], [0.25, 0.25, true, 'look-a']);
  const r = renameRefs(d, new Map([['panel-a', 'panel-b']]), new Map([['look-a', 'look-b']]));
  assert.deepEqual([overlayPanelRefs(r), overlayLookRefs(r)], [['panel-b'], ['look-b']]);
  assert.deepEqual([slideFrom({ x: 0.7, y: 0.4, w: 0.29, h: 0.2 }), slideFrom({ x: 0.4, y: 0.9, w: 0.2, h: 0.1 })], ['right', 'bottom']);
  assert.deepEqual(fitRect({ x: -1, y: 2, w: 3, h: 0 }), { x: 0, y: 0.99, w: 1, h: 0.01 });
});

test('the edits both editors share say what they did, or why nothing changed', () => {
  const names = (p: { id: string }) => p.id;
  const speed = { ref: 'builtin-speed', name: 'Speed', cells: [6, 4] as const };
  const offers = panelOffers({ mine: { panel: BUILTIN_PANELS['builtin-speed']! } }, []);
  assert.deepEqual([offers[0]!.ref, offers[0]!.from, offers.length], ['mine', 'yours', 1 + Object.keys(BUILTIN_PANELS).length]);
  let d = blankOverlay('overlay-1');
  const a = addOffer(d, 0, speed, { x: 0.5, y: 0.5 });
  assert.deepEqual([a.say, a.id], ['Added Speed.', 'part']);
  d = a.design!;
  const m = placePart(d, 0, 'part', { x: 0.1, y: 0.1, w: 0.25, h: 0.25 }, names);
  assert.equal(m.say, 'part: 192, 108, 480 by 270 pixels.');
  const off = takeOffPart(m.design, 0, 'part', names);
  assert.deepEqual([off.design.pages[0]!.parts, off.say], [[], 'part taken off. Undo brings it back.']);
  const alerts = { ref: null, name: 'Alerts in words', cells: [1, 1] as const };
  d = addOffer(d, 0, alerts).design!;
  assert.deepEqual(addOffer(d, 0, alerts), { design: null, id: null, say: 'This page already shows the alerts.' });
  while (d.pages[0]!.parts.length < MAX_PARTS) d = addOffer(d, 0, speed).design!;
  assert.deepEqual(addOffer(d, 0, speed), { design: null, id: null, say: `A page holds ${MAX_PARTS} parts at most.` });
});
