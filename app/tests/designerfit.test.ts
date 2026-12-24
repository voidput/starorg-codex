// What a small element shows (lib/designer/fit.ts): a readout drops its label, then its tone word,
// then shrinks, then shows the value alone; the value is never cut.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readoutFit, tapeGap, textWidth } from '../src/lib/designer/fit.ts';

const base = { label: 'Speed', value: '263', unit: 'm/s', toneWord: 'CAUTION', labelPx: 12, valuePx: 22, row: false };

test('a roomy cell shows everything at the look size', () => {
  assert.deepEqual(readoutFit({ ...base, w: 300, h: 80 }), { label: true, tone: true, unit: true, valuePx: 22, labelPx: 12 });
});

test('narrower: the label goes first, then the tone word', () => {
  const noLabelRow = readoutFit({ ...base, row: true, w: 150, h: 40 });
  assert.equal(noLabelRow.label, false);
  assert.equal(noLabelRow.tone, true);
  const noTone = readoutFit({ ...base, w: 75, h: 40 });
  assert.deepEqual([noTone.label, noTone.tone, noTone.unit], [false, false, true]);
});

test('then the type shrinks, never under the label size, and the value stays whole', () => {
  const f = readoutFit({ ...base, w: 60, h: 40 });
  assert.equal(f.unit, true);
  assert.ok(f.valuePx < 22 && f.valuePx >= 12);
  assert.ok(textWidth(3, f.valuePx) + textWidth(3, f.valuePx * 0.6) + 3 <= 60);
});

test('last the value alone, sized to the width', () => {
  const f = readoutFit({ ...base, value: '1,870', w: 30, h: 30 });
  assert.deepEqual([f.label, f.tone, f.unit], [false, false, false]);
  assert.ok(textWidth(5, f.valuePx) <= 30 || f.valuePx === 8);
});

test('a short cell drops the stacked label before anything else', () => {
  const f = readoutFit({ ...base, w: 400, h: 24 });
  assert.equal(f.label, false);
  assert.equal(f.tone, true);
});

test('the tape keeps its labels clear of the value box', () => {
  assert.ok(tapeGap(100, 4, 12) > tapeGap(400, 4, 12));
  assert.equal(tapeGap(0, 4, 12), 50);
  assert.ok(tapeGap(40, 6, 14) <= 50);
});
