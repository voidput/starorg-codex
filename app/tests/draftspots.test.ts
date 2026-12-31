/** What a click in a draft's drawing means, and where a comment is drawn (lib/designer/draftSpots.ts). */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Scene, ScenePanel, ScenePart } from '../src/lib/designer/anchors.ts';
import { locate } from '../src/lib/designer/anchors.ts';
import { onArea, onPanel, onPart, partBehind, spotAt, spotOf, spotOfMark, widened, type Spot } from '../src/lib/designer/draftSpots.ts';

const part: ScenePart = { kind: 'gauge', name: 'Gauge: Speed', at: [0, 0, 12, 12], reads: 'ship.speed' };
const hidden: ScenePart = { kind: 'text', name: 'Text: Landed', at: [0, 0, 12, 12] };
const panel: ScenePanel = { id: 'a', ref: 'u0', name: 'Speed', box: [0, 0, 500, 1000], parts: [part, hidden] };
const alerts: ScenePanel = { id: 'b', ref: null, name: 'Alerts in words', box: [600, 0, 300, 5], parts: [] };
const scene: Scene = { kind: 'overlay', pages: [{ name: 'Page 1', panels: [panel, alerts] }] };
const spots: Spot[] = [
  { key: 'a', panel, on: onPanel(scene, 0, panel), label: 'Speed', x: 0, y: 0, w: 0.5, h: 1 },
  { key: 'a 0', panel, part, on: onPart(scene, 0, panel, part), label: 'Gauge', x: 0, y: 0, w: 0.25, h: 0.5 },
];

test('a click means the smallest part under it, else the panel, else the page', () => {
  assert.equal(spotAt(spots, 0.1, 0.1)?.key, 'a 0');
  assert.equal(spotAt(spots, 0.4, 0.9)?.key, 'a');
  assert.equal(spotAt(spots, 0.9, 0.9), null);
});

test('a comment is drawn on its part; one that is not drawn just now on its panel', () => {
  assert.equal(spotOf(spots, locate(onPart(scene, 0, panel, part), scene)!), spots[1]);
  assert.equal(spotOf(spots, locate(onPart(scene, 0, panel, hidden), scene)!), spots[0]);
  assert.deepEqual(spotOf(spots, { area: [100, 200, 300, 400] }), { x: 0.1, y: 0.2, w: 0.3, h: 0.4 });
  assert.equal(spotOf(spots, {}), null, 'the whole draft has no mark');
  assert.equal(spotOfMark(spots, { panel: 'a', part: { kind: 'gauge', at: [0, 0, 12, 12] } }), spots[1]);
  assert.equal(spotOfMark(spots, { panel: 'gone' }), null);
});

test('the places wider than the one picked', () => {
  assert.deepEqual(widened(onPart(scene, 0, panel, part), scene).map((x) => x.what), ['part', 'panel', 'page', 'all']);
  assert.deepEqual(widened(onArea(scene, 0, { x: 0, y: 0, w: 0.1, h: 0.1 }), scene).map((x) => x.what), ['area', 'page', 'all']);
  assert.deepEqual(widened({ what: 'all' }, scene).map((x) => x.what), ['all']);
  const own: Scene = { kind: 'panel', pages: [{ name: '', panels: [panel] }] };
  const on = onPart(own, 0, panel, part);
  assert.deepEqual([on.page, on.shape], [undefined, undefined], 'a panel of its own has neither');
  assert.deepEqual(widened(on, own).map((x) => x.what), ['part', 'all']);
});

test('the alerts of an overlay are no panel: a comment on them is an area, large enough for Rust', () => {
  assert.deepEqual(onPanel(scene, 0, alerts), { what: 'area', page: { at: 0, name: 'Page 1' }, area: [600, 0, 300, 10] });
});

test('of parts that share a place the one that is drawn', () => {
  const drawn = { kind: 'gauge', at: '0 0 12 12', reads: 'ship.speed', text: '115' };
  assert.equal(partBehind(drawn, [hidden, part]), part);
  const other = { kind: 'text', name: 'Text: Docked', at: hidden.at };
  assert.equal(partBehind({ kind: 'text', at: '0 0 12 12', reads: null, text: 'Docked' }, [hidden, other]), other);
  assert.equal(partBehind({ ...drawn, at: '1 1 1 1' }, [hidden, part]), null);
});

test('a panel behind a tab that is not open is its tab: for a click, a comment and a change', () => {
  const back: ScenePanel = { ...panel, id: 'a/1', name: 'Power', ref: 'u1', tab: { place: 'a', at: 1 } };
  const front: ScenePanel = { ...panel, tab: { place: 'a', at: 0 } };
  const s: Scene = { kind: 'design', shape: 'wide', pages: [{ name: 'Page 1', panels: [front, back] }] };
  const seen: Spot[] = [
    { key: 'a', panel: front, on: onPanel(s, 0, front), label: 'Speed', x: 0, y: 0, w: 0.5, h: 1 },
    { key: 'a/1', panel: back, on: onPanel(s, 0, back), label: 'Power, tab', behind: true, x: 0.25, y: 0, w: 0.25, h: 0.1 },
  ];
  assert.equal(spotAt(seen, 0.3, 0.05)?.on.panel?.name, 'Power');
  assert.equal(spotAt(seen, 0.3, 0.5)?.on.panel?.name, 'Speed');
  assert.equal(spotOf(seen, locate(onPart(s, 0, back, part), s)!), seen[1]);
  assert.equal(spotOfMark(seen, { panel: 'a/1', part: { kind: 'gauge', at: [0, 0, 12, 12] } }), seen[1]);
  assert.equal(spotOfMark(seen, { panel: 'a/1' }), seen[1]);
  assert.equal(spotOfMark(seen, { panel: 'a', part: { kind: 'gauge', at: [1, 1, 1, 1] } }), null, 'open, and not drawn just now: as before');
});
