/** The instrument styles (lib/designer/instrumentStyle.ts) and a design's own instruments over any theme. */
import assert from 'node:assert/strict';
import test from 'node:test';
import { INSTRUMENTS, facePart, inInstrument, marksIn, parseInstrument, scalePart, tipPart, wallMark, type Round } from '../src/lib/designer/instrumentStyle.ts';
import { BUILTIN_LOOKS, parseLook, lookToCssVars } from '../src/lib/designer/look.ts';
import { parseDesign } from '../src/lib/designer/designs.ts';
import { pageLook } from '../src/lib/designer/viewer.ts';

const g: Round = { cx: 50, cy: 50, r: 46, t: 10, start: -135, sweep: 270 };
const numbers = (d: string) => (d.match(/-?\d+(\.\d+)?/g) ?? []).map(Number);

test('every style draws a track, a level, a wall mark and a shield face; empty draws nothing', () => {
  for (const s of INSTRUMENTS) {
    for (const [a, b] of [[0, 1], [0, 0.5], [0.4, 0.6]] as const) assert.ok(scalePart(s, g, a, b).d.startsWith('M'), `${s} ${a}..${b}`);
    assert.equal(scalePart(s, g, 0, 0).d, '');
    assert.equal(facePart(s, { ...g, start: -40, sweep: 80 }, 0).d, '');
    assert.ok(facePart(s, { ...g, start: -40, sweep: 80 }, 0.04).d.startsWith('M'), `${s}: a face at 4 % is not empty`);
    for (const major of [true, false]) assert.ok(wallMark(s, major, 20, 2).d.startsWith('M'), s);
    for (const p of [scalePart(s, g, 0, 1), tipPart(s, g, 0.5)]) assert.ok(numbers(p.d).every(Number.isFinite), s);
  }
});

test('the least level lights a mark, a full one all of them, and one level never lights fewer than a lower one', () => {
  assert.deepEqual(marksIn(12, 0, 0.01), [0]);
  assert.equal(marksIn(12, 0, 1).length, 12);
  assert.deepEqual(marksIn(12, 0.3, 0.3), []);
  let last = 0;
  for (let v = 0.01; v <= 1; v += 0.01) {
    const n = marksIn(12, 0, v).length;
    assert.ok(n >= last);
    last = n;
  }
});

test('a design’s own instruments go over any theme, and its colours stay the theme’s', () => {
  const doc = { kind: 'design', id: 'd', name: 'D', hints: { shape: 'wide', look: 'neon', instrument: 'blade' }, pages: [{ id: 'a', name: 'A', panels: [], forms: {} }] };
  const d = parseDesign(doc)!.design;
  assert.equal(d.hints.instrument, 'blade');
  for (const theme of [null, 'maker-origin', 'phosphor']) {
    const l = pageLook(d, 0, {}, null, theme);
    const base = BUILTIN_LOOKS[theme ?? 'neon']!;
    assert.equal(l.variants.instrument, 'blade');
    assert.deepEqual({ ...l, variants: null }, { ...base, variants: null });
    assert.equal(l, pageLook(d, 0, {}, null, theme), 'the same object each time: nothing is drawn anew');
  }
  for (const bad of ['classic', 'x', 7, null, 'constructor']) assert.equal(parseInstrument(bad), null);
  assert.equal(parseDesign({ ...doc, hints: { ...doc.hints, instrument: 'url(x)' } })!.design.hints.instrument, undefined);
  assert.equal(inInstrument(BUILTIN_LOOKS.neon!, null), BUILTIN_LOOKS.neon);
});

test('a look saved before there were styles keeps its drawing', () => {
  const { instrument: _i, ...variants } = BUILTIN_LOOKS.neon!.variants;
  const r = parseLook({ ...BUILTIN_LOOKS.neon, variants });
  assert.ok(r.ok && r.look.variants.instrument === undefined && r.issues.length === 0);
  assert.equal(r.ok && lookToCssVars(r.look)['--look-instrument-variant'], 'classic');
});
