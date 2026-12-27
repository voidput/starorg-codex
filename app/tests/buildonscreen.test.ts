// Build on screen (docs/plans/specs/game-overlay.md, Build on screen): where an added part lands,
// duplicate, order and remove, one history for all of it, the inspector's choices and a part's own
// party options through the overlay document, a new overlay of the monitor's shape, and where the
// plates over the game lie.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CANVAS_H, CANVAS_W, CENTRE_CLEAR, MAX_PARTS, addPart, blankOverlay, duplicatePart, newOnScreen, parseOverlay, patchPart, type OverlayDesign, type OverlayPart } from '../src/lib/designer/overlayDesigns.ts';
import { addOffer, copyPart, stepPart, takeOffPart } from '../src/lib/designer/overlayEdit.ts';
import { canRedo, canUndo, record, redo, seal, startHistory, undo } from '../src/lib/designer/history.ts';
import { SHOW_CHOICES, hasParty, panelParty, showChoice, showRule, withParty } from '../src/lib/designer/partOptions.ts';
import { FOLLOW_RULES } from '../src/lib/designer/pageLogic.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { EDGE, clampAt, flagOf, forgetPlaces, inspectorStart, keepFlag, keepPlace, placeOf } from '../src/lib/designer/arrangeFloat.ts';
import type { Panel, PartyEl } from '../src/lib/designer/panel.ts';

const names = (p: OverlayPart) => p.panel ?? 'Alerts';
const speed = { ref: 'builtin-speed', name: 'Speed', cells: [6, 4] as const };
const overlaps = (a: { x: number; y: number; w: number; h: number }, b: typeof a) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const plain = (v: unknown) => JSON.parse(JSON.stringify(v));

test('a part added over the game keeps out of the middle of the screen while there is room', () => {
  let d: OverlayDesign = newOnScreen('overlay-2', 'My overlay', { w: 2560, h: 1440 });
  for (let i = 0; i < MAX_PARTS; i++) {
    const r = addOffer(d, 0, speed, undefined, true);
    assert.ok(r.design && r.id, `part ${i + 1}`);
    d = r.design;
    const p = d.pages[0]!.parts.at(-1)!;
    assert.equal(p.id, r.id);
    // Inside the canvas, and not over another part or the middle.
    assert.ok(p.x >= 0 && p.y >= 0 && p.x + p.w <= 1 + 1e-9 && p.y + p.h <= 1 + 1e-9);
    assert.ok(!overlaps(p, CENTRE_CLEAR), `part ${i + 1} is in the middle`);
    for (const q of d.pages[0]!.parts.slice(0, -1)) assert.ok(!overlaps(p, q), `${p.id} over ${q.id}`);
  }
  const full = addOffer(d, 0, speed, undefined, true);
  assert.equal(full.design, null);
  assert.match(full.say, /12 parts at most/);
  // Without the room outside the middle it takes the middle rather than nothing.
  const big = { ...blankOverlay('overlay-1'), w: 640, h: 360 };
  const r = addPart(big, 0, { panel: 'builtin-speed', cells: [20, 12] }, undefined, true);
  assert.ok(r);
  // Clear of the bar and the drawer too, while there is room.
  const avoid = [{ x: 0, y: 0, w: 0.2, h: 0.8 }, { x: 0.25, y: 0, w: 0.5, h: 0.1 }];
  const off = addOffer(blankOverlay('overlay-1'), 0, speed, undefined, true, avoid).design!.pages[0]!.parts[0]!;
  for (const b of avoid) assert.ok(!overlaps(off, b), `over the chrome: ${JSON.stringify(off)}`);
    // The editor's own add still fills from the upper left, the middle too.
  const e = addPart(blankOverlay('overlay-1'), 0, { panel: 'x', cells: [6, 4] });
  assert.ok(e && e.design.pages[0]!.parts[0]!.x < 0.1);
  // Dropped from the drawer: its middle where it was let go.
  const at = addOffer(blankOverlay('overlay-1'), 0, speed, { x: 0.5, y: 0.5 }, true);
  const p = at.design!.pages[0]!.parts[0]!;
  assert.ok(Math.abs(p.x + p.w / 2 - 0.5) < 1e-4 && Math.abs(p.y + p.h / 2 - 0.5) < 1e-4);
});

test('a new overlay on screen has the monitor shape within the canvas limits', () => {
  const d = newOnScreen('overlay-3', 'My overlay', { w: 2560, h: 1080 });
  assert.deepEqual([d.w, d.h, d.name, d.id, d.pages.length, d.pages[0]!.parts.length], [2560, 1080, 'My overlay', 'overlay-3', 1, 0]);
  const huge = newOnScreen('overlay-3', 'X', { w: 15360, h: 4320 });
  assert.equal(huge.w, CANVAS_W[1]);
  assert.ok(Math.abs(huge.w / huge.h - 15360 / 4320) < 0.01, 'its shape kept');
  const tiny = newOnScreen('overlay-3', 'X', { w: 200, h: 100 });
  assert.ok(tiny.w >= CANVAS_W[0] && tiny.h >= CANVAS_H[0]);
  assert.deepEqual([newOnScreen('overlay-3', 'X', null).w, newOnScreen('overlay-3', 'X', { w: 0, h: 9 }).h], [1920, 1080]);
  // It reads back as itself.
  assert.deepEqual(parseOverlay(plain(d), 'overlay-3')?.design, d);
});

test('duplicate copies a part with its settings just after it; never the alerts or past a full page', () => {
  let d = blankOverlay('overlay-1');
  d = addOffer(d, 0, speed).design!;
  d = addOffer(d, 0, { ref: null, name: 'Alerts', cells: [10, 6] }).design!;
  const id = d.pages[0]!.parts[0]!.id;
  d = patchPart(d, 0, id, { scale: 1.2, effect: 'slide', show: showRule('ship'), party: { hide_me: true, squads: true, my_squad_first: true, my_squad_only: false } });
  const c = copyPart(d, 0, id, names);
  assert.ok(c.design && c.id && c.id !== id);
  const [a, b, alerts] = c.design.pages[0]!.parts;
  assert.equal(b!.id, c.id, 'right after the original');
  assert.equal(alerts!.alerts, true);
  assert.deepEqual({ ...b, id: a!.id, x: a!.x, y: a!.y }, a, 'its own size, effect, rule and party options');
  assert.ok(b!.x > a!.x && b!.y > a!.y, 'a safe margin down and to the right');
  // A copy of a copy gets an id of its own; the original is not changed.
  const cc = duplicatePart(c.design, 0, c.id)!;
  assert.equal(new Set(cc.design.pages[0]!.parts.map((p) => p.id)).size, 4);
  assert.deepEqual(c.design.pages[0]!.parts[0], d.pages[0]!.parts[0]);
  // At the lower right edge it goes to a free place instead.
  const edge = patchPart(d, 0, id, { x: 1 - d.pages[0]!.parts[0]!.w, y: 1 - d.pages[0]!.parts[0]!.h });
  const e = duplicatePart(edge, 0, id)!.design.pages[0]!.parts[1]!;
  assert.ok(e.x + e.w <= 1 + 1e-9 && e.y + e.h <= 1 + 1e-9);
  assert.equal(copyPart(d, 0, alerts!.id, names).design, null);
  assert.match(copyPart(d, 0, alerts!.id, names).say, /alerts once/);
  assert.equal(duplicatePart(d, 0, 'nope'), null);
});

test('order and remove: one step at a time, nothing past either end', () => {
  let d = blankOverlay('overlay-1');
  for (let i = 0; i < 3; i++) d = addOffer(d, 0, speed).design!;
  const ids = () => d.pages[0]!.parts.map((p) => p.id);
  const [p1, p2, p3] = ids();
  const up = stepPart(d, 0, p1!, 1, names);
  assert.deepEqual(up.design!.pages[0]!.parts.map((p) => p.id), [p2, p1, p3]);
  assert.equal(up.id, p1);
  assert.equal(stepPart(d, 0, p3!, 1, names).design, null);
  assert.match(stepPart(d, 0, p1!, -1, names).say, /back already/);
  d = stepPart(d, 0, p3!, -1, names).design!;
  assert.deepEqual(ids(), [p1, p3, p2]);
  const off = takeOffPart(d, 0, p3!, names);
  assert.deepEqual(off.design.pages[0]!.parts.map((p) => p.id), [p1, p2]);
  assert.match(off.say, /Undo brings it back/);
});

test('one history undoes adds, copies, order, settings and removals in turn', () => {
  const start = blankOverlay('overlay-1');
  let h = startHistory(start);
  const go = (n: OverlayDesign | null) => {
    assert.ok(n);
    h = record(seal(h), n);
  };
  go(addOffer(h.now, 0, speed, undefined, true).design);
  const id = h.now.pages[0]!.parts[0]!.id;
  go(copyPart(h.now, 0, id, names).design);
  go(stepPart(h.now, 0, id, 1, names).design);
  go(patchPart(h.now, 0, id, { party: { hide_me: true, squads: false, my_squad_first: true, my_squad_only: false } }));
  go(patchPart(h.now, 0, id, { show: showRule('foot') }));
  go(takeOffPart(h.now, 0, id, names).design);
  const states = [h.now];
  while (canUndo(h)) {
    h = undo(h);
    states.push(h.now);
  }
  assert.equal(states.length, 7);
  assert.deepEqual(h.now, start);
  assert.equal(states[1]!.pages[0]!.parts.find((p) => p.id === id)?.show !== undefined, true, 'the removal undone first');
  while (canRedo(h)) h = redo(h);
  assert.deepEqual(h.now, states[0]);
});

test('Shows offers always and the page logic contexts; a rule from the editor is named, not lost', () => {
  assert.deepEqual(SHOW_CHOICES.map((c) => c.id), ['always', 'ship', 'foot', 'ground', 'quantum', 'mining', 'salvage']);
  for (const c of SHOW_CHOICES) {
    assert.equal(showChoice(showRule(c.id)), c.id);
    if (c.rule) assert.deepEqual(c.rule, FOLLOW_RULES.find((f) => f.context === c.id)!.when);
  }
  assert.equal(showChoice(undefined), 'always');
  assert.equal(showChoice({ signal: 'ship.g', above: 3 }), 'own');
  // The same rule written with its keys in another order is the same choice.
  assert.equal(showChoice({ is: true, signal: 'game.in_ship' } as never), 'ship');
  // A copy each time: changing one does not change the list.
  const r = showRule('ship') as { signal: string };
  r.signal = 'x';
  assert.equal(showChoice(showRule('ship')), 'ship');
  assert.equal(showRule('own'), undefined);
});

test("a part's own party options: read like the panel's, put on every party element, through the document and back", () => {
  const party = BUILTIN_PANELS['builtin-party'] as Panel | undefined;
  assert.ok(party && hasParty(party));
  assert.ok(!hasParty(BUILTIN_PANELS['builtin-speed'] as Panel));
  assert.deepEqual(panelParty(null), { hide_me: false, squads: true, my_squad_first: true, my_squad_only: false });
  const o = { hide_me: true, squads: true, my_squad_first: false, my_squad_only: true };
  const drawn = withParty(party, o);
  const els = JSON.stringify(drawn).match(/"kind":"party"[^}]*/g) ?? [];
  assert.ok(els.length >= 1);
  assert.deepEqual(panelParty(drawn), o);
  // As a party element keeps them: absent where the default.
  const el = drawn.elements.find((e) => e.kind === 'party') as PartyEl | undefined;
  if (el) assert.deepEqual([el.hide_me, el.squads, el.my_squad_first, el.my_squad_only], [true, undefined, false, true]);
  assert.equal(withParty(party, undefined), party, 'none: the panel as it is');
  // In a stack's cases too.
  const stacked: Panel = { ...party, elements: [{ kind: 'stack', at: [0, 0, 12, 12], cases: [{ when: { signal: 'game.in_ship', is: true }, elements: party.elements }], else: party.elements } as never] };
  const all = (p: Panel) => JSON.stringify(p).match(/"kind":"party"/g)?.length ?? 0;
  assert.ok(all(stacked) >= 3, 'cases, else and the shapes');
  assert.equal(JSON.stringify(withParty(stacked, o)).match(/"my_squad_only":true/g)?.length, all(stacked));

  // Through the overlay document: kept on a panel part, dropped from the alerts and when taken off.
  let d = addOffer(blankOverlay('overlay-1'), 0, { ref: 'builtin-party', name: 'Party', cells: [8, 8] }).design!;
  const id = d.pages[0]!.parts[0]!.id;
  d = patchPart(d, 0, id, { party: o });
  const back = parseOverlay(plain(d), 'overlay-1')!;
  assert.deepEqual(back.design.pages[0]!.parts[0]!.party, o);
  assert.deepEqual(back.issues, []);
  assert.equal(patchPart(d, 0, id, { party: undefined }).pages[0]!.parts[0]!.party, undefined);
  assert.ok(!('party' in patchPart(d, 0, id, { party: undefined }).pages[0]!.parts[0]!));
});

test('the plates over the game stay whole on the screen and remember where they were put', () => {
  forgetPlaces();
  assert.deepEqual(clampAt({ x: -50, y: 5000 }, 300, 200, 1280, 720), { x: EDGE, y: 720 - 200 - EDGE });
  assert.deepEqual(clampAt({ x: 100, y: 100 }, 300, 200, 1280, 720), { x: 100, y: 100 });
  // Larger than the screen: its upper left stays on it.
  assert.deepEqual(clampAt({ x: 40, y: 40 }, 2000, 900, 1280, 720), { x: EDGE, y: EDGE });
  assert.equal(placeOf('arr-drawer'), null);
  keepPlace('arr-drawer', { x: 30, y: 40 });
  assert.deepEqual(placeOf('arr-drawer'), { x: 30, y: 40 });
  assert.equal(flagOf('drawer-folded', false), false);
  keepFlag('drawer-folded', true);
  assert.equal(flagOf('drawer-folded', false), true);
  forgetPlaces();
  assert.equal(placeOf('arr-drawer'), null);
  // The inspector starts away from the part, beside a drawer on the left.
  assert.deepEqual(inspectorStart(0.2, 320, 1920, 90, null), { x: 1920 - 320 - 16, y: 90 });
  assert.deepEqual(inspectorStart(0.8, 320, 1920, 90, null), { x: 16, y: 90 });
  assert.deepEqual(inspectorStart(0.8, 320, 1920, 90, { x: 16, w: 340 }), { x: 16 + 340 + 8, y: 90 });
  // On a narrow screen it never leaves it.
  const n = inspectorStart(0.8, 320, 600, 90, { x: 16, w: 340 });
  assert.ok(n.x + 320 <= 600);
});
