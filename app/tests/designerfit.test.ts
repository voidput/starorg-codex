// What a small element shows (lib/designer/fit.ts): a readout drops its tone word, then shrinks
// beside its label, then drops its unit and last its label; the value is never cut.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { FACE_WIDTH, MIN_WORD_PX, SIZE_FACTOR, barFit, readoutFit, labelSize, lampColumns, namesTight, surfaceScale, tapeGap, textWidth, warningHeight, wordPx } from '../src/lib/designer/fit.ts';

const base = { label: 'Speed', value: '263', unit: 'm/s', toneWord: 'CAUTION', labelPx: 12, valuePx: 22, row: false };

test('a roomy cell shows everything at the look size', () => {
  assert.deepEqual(readoutFit({ ...base, w: 300, h: 80 }), { label: true, tone: true, unit: true, valuePx: 22, labelPx: 12 });
});

test('narrower: the tone word goes first, and the figure keeps its name', () => {
  const row = readoutFit({ ...base, row: true, w: 150, h: 40 });
  assert.deepEqual([row.label, row.tone], [true, false]);
  const small = readoutFit({ ...base, w: 75, h: 44 });
  assert.deepEqual([small.label, small.tone, small.unit], [true, false, true]);
  // A long name shrinks to 11 px before it goes.
  const long = readoutFit({ ...base, label: 'Radiation', labelPx: 20, valuePx: 27, unit: '', value: '0.0', w: 90, h: 100 });
  assert.equal(long.label, true);
  assert.ok(long.labelPx >= 11 && long.labelPx < 20);
});

test('a low row has the label beside the value, as large as the line allows ("FOOD 82%")', () => {
  const food = { ...base, label: 'Food', value: '82%', unit: '', toneWord: '', labelPx: 14, valuePx: 18, w: 130, h: 26 };
  const above = readoutFit(food);
  const beside = readoutFit({ ...food, row: true, beside: true });
  assert.ok(above.labelPx < 11, `above it the label is small: ${above.labelPx}`);
  assert.deepEqual([beside.label, beside.labelPx >= 14 * 0.99 || beside.labelPx >= 26 * 0.7 - 0.1], [true, true]);
  assert.ok(beside.valuePx >= above.valuePx);
  // A look's row variant keeps its own 30 % label.
  assert.ok(readoutFit({ ...food, row: true }).labelPx < beside.labelPx);
});

test('wide letters count for more: "90%" and "SCM" are not cut where "900" just fits', () => {
  const px = (value: string) => readoutFit({ ...base, unit: '', toneWord: '', value, valuePx: 40, w: 60, h: 60 }).valuePx;
  assert.ok(px('90%') < px('900'));
  assert.ok(px('SCM') < px('900'));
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

test('a cell too low for a name over the smallest figure drops the stacked label and keeps the tone word', () => {
  const f = readoutFit({ ...base, w: 400, h: 20 });
  assert.equal(f.label, false);
  assert.equal(f.tone, true);
});

test('a value keeps its name: smaller, then the name on two lines, before the name goes', () => {
  // Before: "No armistice" at 12 px is 96 px, wider than 88, so the name went and the value stood alone.
  const law = readoutFit({ label: 'Zone', value: 'No armistice', unit: '', toneWord: '', labelPx: 15, valuePx: 43, row: false, w: 88, h: 136 });
  assert.deepEqual([law.label, law.valuePx >= 9.5], [true, true]);
  // Two words, too wide for one line at 9.5 px: on two.
  const climb = readoutFit({ label: 'Vertical speed', value: '-1.2', unit: 'm/s', toneWord: '', labelPx: 14, valuePx: 25, row: false, w: 70, h: 90 });
  assert.deepEqual([climb.label, climb.lines], [true, 2]);
  // With room above, the value under a two-line name stays large and keeps its unit.
  const high = readoutFit({ label: 'Vertical speed', value: '-1.2', unit: 'm/s', toneWord: '', labelPx: 14, valuePx: 43, row: false, w: 70, h: 200 });
  assert.deepEqual([high.label, high.lines, high.unit, high.valuePx > 12], [true, 2, true, true]);
  // An icon's two characters count on the name's line.
  const plain = readoutFit({ label: 'Vertical speed', value: '-1.2', unit: '', toneWord: '', labelPx: 14, valuePx: 25, row: false, w: 62, h: 90 });
  const icon = readoutFit({ label: 'Vertical speed  ', value: '-1.2', unit: '', toneWord: '', labelPx: 14, valuePx: 25, row: false, w: 62, h: 90 });
  assert.ok(!icon.label || icon.labelPx < plain.labelPx);
  // One word wider than the cell at 9.5 px: no room for the name, so the value stands alone.
  assert.equal(readoutFit({ label: 'CrimeStat', value: '0', unit: '', toneWord: '', labelPx: 15, valuePx: 43, row: false, w: 61, h: 136 }).label, false);
});

test('the tape keeps its labels clear of the value box', () => {
  assert.ok(tapeGap(100, 4, 12) > tapeGap(400, 4, 12));
  assert.equal(tapeGap(0, 4, 12), 50);
  assert.ok(tapeGap(40, 6, 14) <= 50);
});

test('type grows with the screen, not with the panel, and turning a screen changes nothing', () => {
  assert.equal(surfaceScale(390, 844), 1);
  assert.equal(surfaceScale(1024, 768), 1);
  assert.equal(surfaceScale(2560, 720), surfaceScale(720, 2560));
  assert.ok(surfaceScale(2560, 720) > 1.3 && surfaceScale(1920, 1080) > 1.4);
  assert.equal(surfaceScale(7680, 4320), 2.2);
  assert.equal(surfaceScale(0, 0), 1);
  assert.ok(SIZE_FACTOR.m.value === 1 && SIZE_FACTOR.l.value < SIZE_FACTOR.xl.value);
});

test('words shrink to their cell, to 11 px and no further', () => {
  assert.equal(wordPx(6, 400, 20), 20);
  assert.ok(textWidth(6, wordPx(6, 70, 20), true) <= 70.5);
  assert.equal(wordPx(30, 40, 20), MIN_WORD_PX);
});

test('a bar drops its tone word before its words shrink', () => {
  const b = { h: 60, label: 'Food', value: '4%', toneWord: 'WARNING', labelPx: 14, stacked: false };
  assert.deepEqual(barFit({ ...b, w: 400 }), { px: 14, tone: true });
  assert.equal(barFit({ ...b, w: 110 }).tone, false);
  assert.ok(barFit({ ...b, w: 60 }).px < 14);
  assert.equal(barFit({ ...b, w: 400, h: 37 }).tone, false, 'it would be under 11 px');
});

test('a message line that warns covers the titles below it whole or not at all, never their content', () => {
  assert.equal(warningHeight(35, 72.6, 36), 72, 'down to where the content below begins');
  assert.equal(warningHeight(60, 90, 36), 90, 'no title is cut in half');
  assert.equal(warningHeight(100, 200, 36), 100, 'high enough as it is');
  assert.equal(warningHeight(35, 0, 36), 35, 'nothing below it to grow over');
});

test('titles and names on a display at arm\'s length: at least 14 px times its scale, the look\'s own size elsewhere', () => {
  const strip = surfaceScale(2560, 720);
  assert.equal(labelSize(12, strip), 14 * strip);
  assert.equal(labelSize(12, strip, FACE_WIDTH.barlow_condensed), 16 * strip);
  assert.equal(labelSize(11, strip, FACE_WIDTH.orbitron), 12 * strip);
  assert.equal(labelSize(17, strip), 17 * strip, 'a larger one keeps its size');
  assert.equal(labelSize(12, 1), 12);
});

test('a wide face: the body goes plain where its names would not fit, by names and cells alone', () => {
  const lamps = { kind: 'lamps', at: [0, 0, 24, 24], items: [{ signal: 'a.weapons', label: 'Weapons' }, { signal: 'a.quantum', label: 'Quantum' }, { signal: 'a.hull', label: 'Hull' }, { signal: 'a.fuel', label: 'Fuel' }] } as never;
  assert.equal(namesTight([lamps], 240, FACE_WIDTH.orbitron!), true);
  assert.equal(namesTight([lamps], 600, FACE_WIDTH.orbitron!), false);
  assert.equal(namesTight([lamps], 240, 1), false, 'a plain face has nothing to change to');
  assert.equal(namesTight([lamps], 0, FACE_WIDTH.orbitron!), false, 'not measured yet');
});

test('lamps: fewer columns before a name is too small, never rows too low for name and state', () => {
  const l = { n: 7, name: 7, want: 4 };
  assert.equal(lampColumns({ ...l, w: 600, h: 200 }), 4);
  assert.equal(lampColumns({ ...l, w: 240, h: 200 }), 2);
  // Ten lamps in a low band (Landing on an upright phone): five a row leave a name no room, and a
  // cell that small draws the name alone, so four a row in three rows of 23 px.
  assert.equal(lampColumns({ w: 347, h: 71, n: 10, name: 7, want: 5 }), 4);
  assert.equal(lampColumns({ ...l, w: 240, h: 60 }), 4);
  assert.equal(lampColumns({ ...l, w: 0, h: 0 }), 4);
});

test('a title inside the frame gives its accent notch room; a tab, an elbow, an underline or a title in the bar draw none', async () => {
  const { TITLE_NOTCH, titleNotch, titleRoom } = await import('../src/lib/designer/fit.ts');
  const { BUILTIN_LOOKS } = await import('../src/lib/designer/look.ts');
  const inst = BUILTIN_LOOKS['starorg-instrument']!;
  assert.equal(titleNotch(inst.frame), TITLE_NOTCH);
  assert.equal(titleRoom(200, inst.frame), 200 - TITLE_NOTCH);
  assert.equal(titleRoom(200, inst.frame, 70), 200 - 70 - TITLE_NOTCH);
  for (const frame of ['tab', 'elbow', 'underline'] as const) assert.equal(titleNotch({ frame, title_at: 'inside' }), 0, frame);
  assert.equal(titleNotch({ frame: 'box', title_at: 'bar' }), 0);
  assert.equal(titleRoom(200, { frame: 'tab', title_at: 'inside' }), 184);
  // The CSS draws the notch on exactly those frames, and the title stays a block (its ellipsis works).
  const css = readFileSync(new URL('../src/components/designer/customPanel.css', import.meta.url), 'utf8');
  assert.match(css, /\[data-title-at='inside'\]:not\(\[data-frame='elbow'\], \[data-frame='underline'\], \[data-frame='tab'\], \[data-bare\]\) \.cp-title::before/);
  const title = /\n\.cp-title \{([^}]*)\}/.exec(css)![1]!;
  assert.doesNotMatch(title, /display:\s*inline-flex/);
  assert.match(title, /text-overflow: ellipsis/);
  const notch = /\.cp-title::before \{([^}]*)\}/.exec(css)![1]!;
  const px = [...notch.matchAll(/(?:width|margin-right): (\d+)px/g)].reduce((a, m) => a + Number(m[1]), 0);
  assert.equal(px, TITLE_NOTCH);
});
