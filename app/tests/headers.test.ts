// The header row over a cockpit's pages (src/lib/designer/headers.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { switchesOf } from '../src/lib/designer/appSwitch.ts';
import { HEADER_ID, defaultHeader, fitHeader, fitMicro, forDevice, headerFor, headerRef, isRow, microParts, ownHeader, withHeader, withoutPlace } from '../src/lib/designer/headers.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { docForSave, dropPanel, emptyLayouts, loadLayouts, putHeader, putPanel } from '../src/lib/designer/layouts.ts';
import { signalsForDesign } from '../src/lib/designer/deviceSignals.ts';
import { BUILTIN_DESIGNS } from '../src/lib/designer/builtins/designs.ts';
import type { Panel } from '../src/lib/designer/panel.ts';

const row = BUILTIN_PANELS[HEADER_ID]!;
const user = { mine: { panel: { ...row, name: 'Mine' } as Panel } };

test('nothing chosen is no header anywhere', () => {
  for (const h of [null, {}, { by_window: {} }]) for (const w of ['display', 'display-2', 'device', 'main']) assert.equal(headerFor(h, w, user), null);
  assert.equal(emptyLayouts().headers, null);
});

test('one for all displays; a display may have its own or none', () => {
  const h = { default: HEADER_ID, by_window: { 'display-2': 'mine', 'display-3': null } };
  assert.equal(headerFor(h, 'display', user)?.name, row.name);
  assert.equal(headerFor(h, 'device', user)?.name, row.name);
  assert.equal(headerFor(h, 'display-2', user)?.name, 'Mine');
  assert.equal(headerFor(h, 'display-3', user), null);
  assert.equal(ownHeader(h, 'display'), undefined);
  assert.equal(ownHeader(h, 'display-3'), null);
});

test('a header whose panel was deleted is no header, and no error', () => {
  const h = { default: HEADER_ID, by_window: { display: 'gone' } };
  assert.equal(headerRef(h, 'display'), 'gone');
  assert.equal(headerFor(h, 'display', user), null);
  assert.equal(headerFor({ default: 'gone' }, 'main', {}), null);
});

test('damaged choices are none', () => {
  for (const h of [{ default: 5 }, { default: '' }, { by_window: [] }, { by_window: { display: {} } }, { default: '__proto__' }]) assert.equal(headerFor(h as never, 'display', user), null);
  assert.equal(headerRef({ default: 'a' }, 'constructor'), 'a');
});

test('a change touches its own place only, and nothing left is nothing kept', () => {
  let h = withHeader(null, null, HEADER_ID);
  h = withHeader(h, 'display-2', null);
  assert.deepEqual(h, { default: HEADER_ID, by_window: { 'display-2': null } });
  assert.deepEqual(withHeader({ ...h, later: 1 }, null, null), { by_window: { 'display-2': null }, later: 1 });
  assert.equal(withHeader({ default: 'a' }, null, null), null);
  assert.deepEqual(withHeader(h, 'display-2', undefined), { default: HEADER_ID });
  assert.equal(defaultHeader(h), HEADER_ID);
});

test('the file keeps the choice through every other save', () => {
  const doc = { v: 1, rev: 4, panels: {}, looks: {}, layouts: [], overlays: {}, headers: { default: 'mine', by_window: { display: null }, later: true } };
  const l = loadLayouts({ state: 'ok', doc } as never);
  assert.deepEqual(docForSave(l).headers, doc.headers);
  const put = putPanel(l, 'mine', user.mine.panel);
  assert.deepEqual(put.headers, doc.headers);
  // The panel goes, the choice stays as it is: the header is not drawn, and an undo brings both back.
  assert.deepEqual(dropPanel(put, 'mine').headers, doc.headers);
  assert.equal('headers' in docForSave(emptyLayouts()), false);
  assert.deepEqual(putHeader(emptyLayouts(), null, 'mine').headers, { default: 'mine' });
});

test('the ready-made one is a row, and its keys are at least a finger wide on every screen', () => {
  assert.ok(isRow(row));
  assert.equal(isRow({ ...row, size: { default: [8, 4], min: [8, 3] } } as Panel), false);
  for (const w of [2560, 1920, 1280, 1024, 768, 720, 600, 430, 390, 360, 320]) {
    const p = fitHeader(row, w);
    assert.ok(p.elements.length >= 1);
    let to = 0;
    for (const e of p.elements) {
      if (e.kind === 'app_switch') assert.ok((e.at[2] * w) / 24 >= 44, `${w}: ${e.switch} is ${(e.at[2] * w) / 24}`);
      assert.ok(Number.isInteger(e.at[0]) && e.at[0] >= to && e.at[0] + e.at[2] <= 24, `${w}: ${e.at}`);
      to = e.at[0] + e.at[2];
    }
    assert.equal(to, 24, `${w}: the row is filled`);
  }
});

test('a narrow screen leaves out the last listed first; a wide one changes nothing', () => {
  assert.equal(fitHeader(row, 1920), row);
  assert.equal(fitHeader(row, 0), row);
  const at390 = fitHeader(row, 390).elements;
  assert.ok(at390.length < row.elements.length);
  assert.deepEqual(at390[0], { ...row.elements[0], at: at390[0]!.at });
  assert.deepEqual(at390.map((e) => e.kind), row.elements.slice(0, at390.length).map((e) => e.kind));
  // Listed first is kept, wherever it stands in the row.
  const [a, b, c] = row.elements as [never, never, never];
  const odd = { ...row, elements: [{ ...(c as object), at: [16, 0, 8, 24] }, { ...(a as object), at: [0, 0, 8, 24] }, { ...(b as object), at: [8, 0, 8, 24] }] } as unknown as Panel;
  assert.deepEqual(fitHeader(odd, 90).elements.map((e) => e.at), [[0, 0, 24, 24]]);
  assert.equal((fitHeader(odd, 90).elements[0] as { switch: string }).switch, 'game_overlay');
});

test('a device reads the header row signals with its screen', () => {
  const d = BUILTIN_DESIGNS[0]!.design;
  const p = { ...row, elements: [{ kind: 'readout', at: [0, 0, 24, 24], signal: 'ship.boost' }] } as unknown as Panel;
  assert.ok(signalsForDesign(d, {}, null, p).includes('ship.boost'));
});

const of = (...elements: unknown[]) => ({ ...row, elements }) as Panel;
const place = (at: number[]) => ({ kind: 'readout', at, signal: 'pc.place' });
const sw = (at: number[]) => ({ kind: 'app_switch', at, switch: 'relay' });

test('the ready-made one shows no place: the cockpits under it do', () => {
  assert.deepEqual(row.elements.map((e) => e.kind), ['app_switch', 'app_switch', 'app_switch', 'app_switch', 'clock']);
  assert.equal(withoutPlace(row), row);
});

test('a window that hides the place gets the row without it, and it is filled', () => {
  const p = withoutPlace(of(place([0, 0, 12, 24]), sw([12, 0, 6, 24]), { kind: 'clock', at: [18, 0, 6, 24] }))!;
  assert.deepEqual(p.elements.map((e) => e.at), [[0, 0, 12, 24], [12, 0, 12, 24]]);
  assert.equal(withoutPlace(of(place([0, 0, 24, 24]))), null);
});

test('a device gets no app switch in its header; with nothing left there is none', () => {
  // The ready-made one leaves a clock only, which every phone shows: no row.
  assert.equal(forDevice(row), null);
  assert.deepEqual(forDevice(of(sw([0, 0, 12, 24]), { kind: 'clock', at: [12, 0, 6, 24] }, { kind: 'text', at: [18, 0, 6, 24], text: 'Mine' }))!.elements.map((e) => e.kind), ['clock', 'text']);
  const own = of({ kind: 'clock', at: [0, 0, 24, 24] });
  assert.equal(forDevice(own), own);
  assert.equal(forDevice(of(sw([0, 0, 12, 24]), place([12, 0, 12, 24]))), null);
  const plain = of({ kind: 'clock', at: [0, 0, 8, 24] }, { kind: 'page', at: [16, 0, 8, 24], go: 'next' });
  assert.equal(forDevice(plain), plain);
  // In a stack too, and in an arrangement for one shape.
  const stack = { kind: 'stack', at: [0, 0, 12, 24], cases: [{ when: { signal: 'ship.boost', is: true }, elements: [sw([0, 0, 24, 24])] }] };
  const text = { kind: 'text', at: [0, 0, 24, 24], text: 'On foot' };
  assert.equal(forDevice(of(stack)), null);
  assert.deepEqual(forDevice(of({ ...stack, else: [text] }))!.elements, [{ ...stack, cases: [{ ...stack.cases[0], elements: [] }], else: [text] }]);
  assert.equal(forDevice({ ...plain, shapes: { strip: { elements: [sw([0, 0, 24, 24])] } } } as unknown as Panel)!.shapes, undefined);
});

test('an indicator with a press of its own keeps a finger of room', () => {
  const lamp = (x: number, press?: object) => ({ kind: 'lamp', at: [x, 0, 12, 24], when: { signal: 'ship.boost', is: true }, label: 'Boost', ...(press ? { press } : {}) });
  assert.equal(fitHeader(of(lamp(0), lamp(12)), 150).elements.length, 2);
  assert.equal(fitHeader(of(lamp(0), lamp(12, { tap: 'v_lights' })), 150).elements.length, 1);
});

test('the ready-made header has no relay key: the relay is not part of the app, and a dead key would stand on every display', () => {
  const ids = switchesOf(row);
  assert.deepEqual(ids, ['telemetry', 'alert_sounds', 'game_overlay', 'page_follow']);
});

test('app switches and clocks are small keys beside the tabs; anything else is a row', () => {
  const parts = microParts(row)!;
  assert.equal(parts.length, 5);
  assert.equal(microParts(of(sw([0, 0, 12, 24]), place([12, 0, 12, 24]))), null);
  assert.equal(microParts(of({ kind: 'clock', at: [0, 0, 24, 24] })), null);
  assert.equal(fitMicro(parts, 1707, 44).length, 5);
  assert.deepEqual(fitMicro(parts, 390, 44).map((e) => e.kind === 'app_switch' && e.switch), ['telemetry', 'alert_sounds', 'game_overlay']);
  assert.equal(fitMicro(parts, 60, 44).length, 1);
});
