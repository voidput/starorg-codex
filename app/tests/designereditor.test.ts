// The panel editor's model (lib/designer/editor.ts): adding, moving and resizing on the 24 by 24
// grid without overlaps, stacks entered one level, per-shape arrangements, issues and Save.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { PALETTE, addElement, blankPanel, canSave, changeKind, copyName, customise, defaultKindFor, duplicateElement, editorIssues, freshId, issueTarget, kindsFor, layerOf, moveElement, patchElement, removeElement, reorderElement, resetArrangement, resizeElement } from '../src/lib/designer/editor.ts';
import { ELEMENT_KINDS, MAX_ELEMENTS, parsePanel, type Panel } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';

const top = { arr: 'default' } as const;
const ok = <T extends { ok: boolean }>(r: T) => {
  assert.ok(r.ok, JSON.stringify(r));
  return r as Extract<T, { ok: true }>;
};

test('the palette offers every version 1 kind', () => {
  assert.deepEqual([...PALETTE].sort(), [...ELEMENT_KINDS].sort());
});

test('a dragged-in signal takes the default kind of 5.1; "Draw as" lists only kinds that accept it', () => {
  assert.equal(defaultKindFor(signalDef('ship.fuel.hydrogen')!), 'bar');
  assert.equal(defaultKindFor(signalDef('control.gear')!), 'lamp');
  assert.equal(defaultKindFor(signalDef('ship.heading')!), 'tape');
  assert.ok(kindsFor(signalDef('ship.heading')!).includes('compass'));
  assert.ok(!kindsFor(signalDef('control.gear')!).includes('bar'));
});

test('add places at the drop point when free, else the first free place; never overlapping', () => {
  let p = blankPanel();
  p = ok(addElement(p, top, 'readout', { signal: 'ship.speed', x: 0, y: 0 })).panel;
  const r = ok(addElement(p, top, 'bar', { signal: 'ship.fuel.hydrogen', x: 2, y: 2 }));
  assert.deepEqual(r.panel.elements[1]!.at, [0, 8, 24, 5], 'the drop point is taken: first free place');
  const parsed = parsePanel(r.panel, { source: 'stored' });
  assert.ok(parsed.ok && parsed.issues.length === 0, JSON.stringify(parsed));
});

test('move and resize snap back onto another element; keyboard steps are moves by one', () => {
  let p = blankPanel();
  p = ok(addElement(p, top, 'readout', { signal: 'ship.speed', x: 0, y: 0 })).panel; // 12x8 at 0,0
  p = ok(addElement(p, top, 'readout', { signal: 'ship.g', x: 12, y: 0 })).panel; // 12x8 at 12,0
  assert.equal(moveElement(p, top, 1, 6, 0), null, 'onto the first: snaps back');
  const moved = moveElement(p, top, 1, 12, 1)!;
  assert.deepEqual(moved.elements[1]!.at, [12, 1, 12, 8]);
  assert.equal(resizeElement(p, top, 0, 13, 8), null);
  assert.deepEqual(resizeElement(p, top, 0, 12, 24)!.elements[0]!.at, [0, 0, 12, 24]);
  assert.deepEqual(moveElement(p, top, 1, 99, 99)!.elements[1]!.at, [12, 16, 12, 8], 'clamped into the grid');
});

test('stacks: children live inside the stack, move with it, and a resize may not cut them off', () => {
  let p = blankPanel();
  p = ok(addElement(p, top, 'stack', { x: 0, y: 0 })).panel;
  const inCase = { arr: 'default', stack: { index: 0, branch: 0 } } as const;
  assert.deepEqual(layerOf(p, inCase)!.within, [0, 0, 12, 12]);
  p = ok(addElement(p, inCase, 'lamp', { signal: 'control.gear', x: 4, y: 4 })).panel;
  assert.deepEqual(layerOf(p, inCase)!.elements[0]!.at, [4, 4, 8, 5]);
  const moved = moveElement(p, top, 0, 10, 10)!;
  assert.deepEqual(layerOf(moved, inCase)!.elements[0]!.at, [14, 14, 8, 5]);
  assert.equal(resizeElement(p, top, 0, 6, 6), null);
  assert.ok(parsePanel(moved, { source: 'stored' }).ok);
});

test('remove, duplicate, reorder, patch and change kind', () => {
  let p = blankPanel();
  p = ok(addElement(p, top, 'bar', { signal: 'ship.hull' })).panel;
  p = patchElement(p, top, 0, { label: 'Hull', tones: [{ below: 0.3, tone: 'danger' }], at: [9, 9, 1, 1] });
  assert.equal((p.elements[0] as { label?: string }).label, 'Hull');
  assert.deepEqual(p.elements[0]!.at, [0, 0, 24, 5], 'patch never moves');
  p = patchElement(p, top, 0, { label: undefined });
  assert.ok(!('label' in p.elements[0]!));
  p = ok(duplicateElement(p, top, 0)).panel;
  assert.deepEqual(p.elements[1]!.at, [0, 5, 24, 5]);
  const re = reorderElement(p, top, 1, -1);
  assert.equal(re.index, 0);
  p = changeKind(p, top, 0, 'gauge');
  assert.equal(p.elements[0]!.kind, 'gauge');
  assert.equal((p.elements[0] as { signal: string }).signal, 'ship.hull');
  assert.equal(removeElement(p, top, 0).elements.length, 1);
});

test('arrangements: customise copies the default; reset removes it', () => {
  const p = BUILTIN_PANELS['builtin-speed']!;
  const c = customise(p, 'tall');
  assert.deepEqual(c.shapes!.tall!.elements, p.elements);
  const moved = moveElement(c, { arr: 'tall' }, 0, 0, 1);
  assert.ok(moved === null || moved.elements === c.elements, 'the default is untouched');
  assert.equal(resetArrangement(c, 'tall').shapes, undefined);
});

test('issues: an unbound element blocks Save with words naming it; fixing it unblocks', () => {
  let p = blankPanel();
  p = ok(addElement(p, top, 'bar')).panel;
  p = ok(addElement(p, top, 'button')).panel;
  let rows = editorIssues(p);
  assert.equal(canSave(rows), false);
  assert.ok(rows.some((r) => /Bar: no signal: Pick a signal/.test(r.text) && r.target?.index === 0));
  assert.ok(rows.some((r) => /Pick an action/.test(r.text)));
  p = patchElement(p, top, 0, { signal: 'ship.hull' });
  p = patchElement(p, top, 1, { action: 'v_lights' });
  rows = editorIssues(p);
  assert.equal(canSave(rows), true, JSON.stringify(rows));
  // An empty lamp row blocks too (it would be dropped).
  p = ok(addElement(p, top, 'lamps')).panel;
  assert.equal(canSave(editorIssues(p)), false);
});

test('the touch check names small buttons on a touch frame only', () => {
  let p: Panel = { ...blankPanel(), elements: [{ kind: 'button', at: [0, 0, 4, 4], action: 'v_lights' }] };
  assert.equal(editorIssues(p).length, 0);
  const rows = editorIssues(p, { touchTile: { w: 240, h: 240 } });
  assert.equal(rows.length, 1);
  assert.match(rows[0]!.text, /40 by 40 px on a touch screen/);
  p = { ...p, elements: [{ kind: 'button', at: [0, 0, 5, 5], action: 'v_lights' }] };
  assert.equal(editorIssues(p, { touchTile: { w: 240, h: 240 } }).length, 0);
});

test('the element cap: 48 at most, nested ones count', () => {
  let p = blankPanel();
  for (let i = 0; i < MAX_ELEMENTS; i++) {
    const r = addElement(p, top, 'frame');
    if (!r.ok) break;
    p = r.panel;
  }
  assert.equal(p.elements.length, 24, 'frames 24x1: the grid fills first');
  const small: Panel = { ...blankPanel(), elements: Array.from({ length: MAX_ELEMENTS }, (_, i) => ({ kind: 'frame' as const, at: [i % 24, Math.floor(i / 24), 1, 1] as [number, number, number, number] })) };
  const r = addElement(small, top, 'frame');
  assert.equal(r.ok, false);
  assert.equal(!r.ok && r.reason, 'too_many');
});

test('names, ids and issue paths', () => {
  assert.equal(copyName('Speed', ['Speed (copy)']), 'Speed (copy 2)');
  assert.ok(copyName('x'.repeat(40), []).length <= 40);
  const ids = ['panel-00000000'];
  let n = 0;
  const id = freshId('panel', ids, () => (n++ < 8 ? 0 : 0.5));
  assert.match(id, /^panel-[0-9a-z]{8}$/);
  assert.notEqual(id, ids[0]);
  assert.deepEqual(issueTarget('shapes.tall.elements.3.signal'), { arr: 'tall', index: 3 });
  assert.deepEqual(issueTarget('elements.1.cases.0.elements.2'), { arr: 'default', index: 1 });
  assert.equal(issueTarget('size'), null);
});

test('tile size and what the canvas draws for a layer', async () => {
  const { tileSize, drawLayer, sameJson } = await import('../src/lib/designer/editor.ts');
  assert.deepEqual(tileSize({ w: 1920, h: 1080 }, [8, 6], 'default'), { w: 640, h: 540 });
  const t = tileSize({ w: 1920, h: 1080 }, [8, 6], 'tall');
  assert.ok(t.h > t.w);
  assert.ok(Math.abs(t.w * t.h - 640 * 540) / (640 * 540) < 0.01);
  let p = blankPanel();
  p = ok(addElement(p, top, 'readout', { signal: 'ship.speed', x: 12, y: 12 })).panel;
  p = ok(addElement(p, top, 'stack', { x: 0, y: 0 })).panel;
  const inCase = { arr: 'default', stack: { index: 1, branch: 0 } } as const;
  p = ok(addElement(p, inCase, 'lamp', { signal: 'control.gear', x: 0, y: 0 })).panel;
  const d = drawLayer(p, inCase);
  assert.deepEqual(d.elements.map((e) => e.kind), ['readout', 'lamp']);
  assert.equal(drawLayer(customise(p, 'wide'), { arr: 'wide' }).shapes, undefined);
  assert.ok(sameJson(drawLayer(p, top).elements, p.elements));
});
