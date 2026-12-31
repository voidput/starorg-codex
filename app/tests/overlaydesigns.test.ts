// Overlay designs (lib/designer/overlayDesigns.ts): the cases shared with Rust, the document in
// the layouts file, editing, snapping and another canvas size.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  MAX_OVERLAY_PAGES, MAX_PARTS, OVERLAY_SLOTS, PART_SCALE, addOverlayPage, addPart, blankOverlay, canvasOf, duplicateOverlayPage, fitRect, forSize, freeOverlaySlot, fromSource, moveOverlayPage, orderPart, overlayLookRefs, overlayPanelRefs, parseOverlay,
  patchPart, playsSound, removeOverlayPage, removePart, renameRefs, partScale, safePx, slideFrom, snapMove, snapResize, snapScale, stepScale, type OverlayDesign,
} from '../src/lib/designer/overlayDesigns.ts';
import { monitorCanvases } from '../src/lib/designer/monitorCanvases.ts';
import { addOffer, panelOffers, placePart, sizePart, takeOffPart } from '../src/lib/designer/overlayEdit.ts';
import { record, redo, seal, startHistory, undo } from '../src/lib/designer/history.ts';
import { LEAST_LABEL_PX, labelSize } from '../src/lib/designer/fit.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { docForSave, dropOverlayDesign, loadLayouts, putOverlayDesign } from '../src/lib/designer/layouts.ts';
import { builtinLogic, followStep, parseLogic, startFollow } from '../src/lib/designer/pageLogic.ts';
import { ruleValue } from '../src/lib/designer/values.ts';
import { GROUP_NOTES, partGroups } from '../src/lib/designer/partList.ts';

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

test('a corner scales the part: its shape and opposite corner kept, its size with it, within the limits', () => {
  const d = { w: 1920, h: 1080 };
  const r = { x: 0.2, y: 0.3, w: 0.2, h: 0.25 };
  const aspect = (q: { w: number; h: number }) => (q.w * d.w) / (q.h * d.h);
  // Dragged right and down, 10 % along the diagonal (a little off it too): 10 % larger, upper left stays.
  const big = snapScale(d, r, 1, { x: 'right', y: 'bottom' }, 0.02, 0.025, [], 0);
  assert.deepEqual([big.rect.x, big.rect.y, big.scale], [0.2, 0.3, 1.1]);
  assert.ok(Math.abs(aspect(big.rect) - aspect(r)) < 1e-3, 'its shape is kept');
  // Dragged off the diagonal: the drag along it counts, the shape stays.
  const off = snapScale(d, r, 1, { x: 'right', y: 'bottom' }, 0.04, 0, [], 0);
  assert.ok(Math.abs(aspect(off.rect) - aspect(r)) < 1e-3);
  // From the upper left corner: the lower right one stays where it was.
  const small = snapScale(d, r, 0.8, { x: 'left', y: 'top' }, 0.05, 0.0625, [], 0);
  assert.ok(Math.abs(small.rect.x + small.rect.w - 0.4) < 1e-4 && Math.abs(small.rect.y + small.rect.h - 0.55) < 1e-4);
  assert.equal(small.scale, 0.6);
  assert.ok(Math.abs(small.rect.w / r.w - 0.75) < 1e-4, 'box and size by the same factor');
  // Never under 40 % or over 300 %, nor off the canvas; the box stops with it.
  const least = snapScale(d, r, 1, { x: 'right', y: 'bottom' }, -1, -1, [], 0);
  assert.deepEqual([least.scale, least.rect.w], [PART_SCALE[0], 0.08]);
  const most = snapScale(d, { x: 0, y: 0, w: 0.1, h: 0.1 }, 1, { x: 'right', y: 'bottom' }, 5, 5, [], 0);
  assert.deepEqual([most.scale, most.rect.w], [PART_SCALE[1], 0.3]);
  const edge = snapScale(d, { x: 0.7, y: 0.1, w: 0.2, h: 0.2 }, 1, { x: 'right', y: 'bottom' }, 1, 1, [], 0);
  assert.deepEqual([edge.rect.x + edge.rect.w, edge.scale], [1, 1.5], 'the canvas edge stops it');
  // The dragged corner snaps on the nearer axis; Alt (0) does not.
  const beside = [{ x: 0.8, y: 0.6, w: 0.1, h: 0.1 }];
  const snapped = snapScale(d, { x: 0.5, y: 0.1, w: 0.2, h: 0.2 }, 1, { x: 'right', y: 'bottom' }, 0.098, 0.098, beside, 8);
  assert.deepEqual([Math.round((snapped.rect.x + snapped.rect.w) * 1e4) / 1e4, snapped.guides, snapped.scale], [0.8, { x: 0.8, y: null }, 1.5]);
  assert.equal(snapScale(d, { x: 0.5, y: 0.1, w: 0.2, h: 0.2 }, 1, { x: 'right', y: 'bottom' }, 0.098, 0.098, beside, 0).guides.x, null);
  assert.deepEqual(snapScale(d, { x: 0.5, y: 0.1, w: 0.2, h: 0.2 }, 1, { x: 'right', y: 'bottom' }, 0.281, 0.281, [], 8).guides.x, 1 - safePx(d) / 1920);
  // A Size stepper: around the centre, on the canvas.
  const st = stepScale(r, 1, 0.85);
  assert.equal(st.scale, 0.85);
  assert.ok(Math.abs(st.rect.x + st.rect.w / 2 - 0.3) < 1e-4 && Math.abs(st.rect.y + st.rect.h / 2 - 0.425) < 1e-4);
  assert.deepEqual(stepScale({ x: 0, y: 0, w: 0.5, h: 0.5 }, 1, 3), { rect: { x: 0, y: 0, w: 1, h: 1 }, scale: 2 }, 'no larger than the canvas');
  assert.equal(stepScale(r, 1, 0.1).scale, PART_SCALE[0]);
  // The type size it is drawn at: the canvas's times its own; names never under the panels' least.
  assert.equal(partScale({ w: 3840, h: 2160 }, { scale: 0.5 }), 1);
  assert.equal(partScale(d, {}), 1);
  assert.equal(labelSize(14, 1, 1, 0.6), LEAST_LABEL_PX);
  assert.equal(labelSize(14, 1, 1, 0.8), 14 * 0.8);
  assert.equal(labelSize(8, 1, 1, 0.5), 8, 'a look whose own names are smaller keeps them');
  assert.equal(labelSize(12, 1, 1, 1.5), 18, 'larger: in proportion, not the arm\'s length least');
  assert.equal(labelSize(12, 2, 1, 1.5), 42, 'on a 4K canvas: its least, then in proportion');
});

test('scaling is a step to undo; a corner drag and the stepper say the size', () => {
  const names = (p: { id: string }) => p.id;
  let d = blankOverlay('overlay-1');
  d = addOffer(d, 0, { ref: 'builtin-speed', name: 'Speed', cells: [6, 4] }, { x: 0.5, y: 0.5 }).design!;
  const p0 = d.pages[0]!.parts[0]!;
  let h = startHistory(d);
  const drag = snapScale(d, p0, 1, { x: 'right', y: 'bottom' }, -p0.w * 0.15, -p0.h * 0.15, [], 0);
  const a = placePart(h.now, 0, 'part', drag.rect, names, drag.scale);
  assert.match(a.say, /, size 85 %\.$/);
  h = seal(record(h, a.design, 'size-0-part'));
  const b = sizePart(h.now, 0, 'part', 0.9, names)!;
  assert.match(b.say, /size 90 %/);
  h = record(h, b.design);
  assert.equal(h.now.pages[0]!.parts[0]!.scale, 0.9);
  h = undo(h);
  assert.equal(h.now.pages[0]!.parts[0]!.scale, 0.85);
  h = undo(h);
  assert.deepEqual(h.now.pages[0]!.parts[0], p0, 'back to where it was, without a size');
  h = redo(redo(h));
  assert.equal(h.now.pages[0]!.parts[0]!.scale, 0.9);
  // Back to 100 %: the field is left out again, so the file is as an older build wrote it.
  const one = sizePart(h.now, 0, 'part', 1, names)!.design.pages[0]!.parts[0]!;
  assert.equal('scale' in one, false);
  // A move keeps the size and says it.
  assert.match(placePart(h.now, 0, 'part', { x: 0.1, y: 0.1, w: 0.2, h: 0.2 }, names).say, /size 90 %/);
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

test('Team: its parts say they show over the game, and on a stream only from a panel overlay with teammates on', () => {
  const offers = panelOffers({}, []).map((o) => ({ ref: o.ref, name: o.panel.name, from: o.from }));
  const team = partGroups(offers).find((g) => g.id === 'built-in:Team');
  assert.ok(team && team.rows.length > 0);
  assert.ok(team.rows.every((r) => r.note === 'Over the game; on a stream only in a panel overlay with Show teammates on'));
  assert.equal(GROUP_NOTES.Team, team.rows[0]!.note);
  // What the note says is so: a design read for a stream has no Teammates switch; a panel overlay's is "Show teammates on stream".
  const rust = readFileSync(new URL('../src-tauri/src/designer/overlay_design.rs', import.meta.url), 'utf8');
  assert.match(rust, /teammates: false,/);
  assert.match(readFileSync(new URL('../src/components/designer/PanelOverlayDialog.svelte', import.meta.url), 'utf8'), /Show teammates on stream/);
});

test('No box: kept on a panel, never on the alerts, and taken off again', () => {
  const read = (x: object) => parseOverlay({ kind: 'overlay', id: 'overlay-1', name: 'A', w: 1920, h: 1080, look: 'hud', pages: [{ id: 'p', name: 'P', parts: [{ id: 'a', x: 0.1, y: 0.1, w: 0.2, h: 0.2, effect: 'fade', ...x }] }] })!.design;
  const d = read({ panel: 'builtin-speed', bare: true });
  assert.equal(d.pages[0]!.parts[0]!.bare, true);
  assert.ok(!('bare' in read({ alerts: true, bare: true }).pages[0]!.parts[0]!));
  assert.ok(!('bare' in read({ panel: 'builtin-speed', bare: 'yes' }).pages[0]!.parts[0]!));
  assert.ok(!('bare' in patchPart(d, 0, 'a', { bare: false }).pages[0]!.parts[0]!));
  assert.equal(patchPart(d, 0, 'a', { effect: 'slide' }).pages[0]!.parts[0]!.bare, true);
});
