/** A comment stays with its part across an assistant's rounds (lib/designer/anchors.ts). */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { DesignCommentOn } from '../src/lib/contract/designDrafts.ts';
import { demoCockpitDoc } from '../src/lib/contract/mock-cockpit.ts';
import { MAX_NAME_KEPT, goneWords, keptName, locate, perhapsWords, placeName, sceneOf, thousandths, type Scene, type ScenePanel, type ScenePart } from '../src/lib/designer/anchors.ts';
import { designsOf, loadLayouts } from '../src/lib/designer/layouts.ts';
import { buildPreview, exportDesign, exportPanel } from '../src/lib/designer/share.ts';
import { panelFor } from '../src/lib/designer/viewer.ts';

const part = (kind: string, name: string, at: ScenePart['at'], reads?: string): ScenePart => ({ kind, name, at, ...(reads ? { reads } : {}) });
const SPEED = part('gauge', 'Gauge: Speed', [0, 0, 12, 10], 'ship.speed');
const NOTE = part('text', 'Text: Hello', [0, 12, 24, 4]);
const panel = (id: string, ref: string, name: string, x: number, parts: ScenePart[] = [SPEED, NOTE]): ScenePanel => ({ id, ref, name, box: [x, 0, 200, 500], parts });
const scene = (pages: [string, ScenePanel[]][], shape: Scene['shape'] = 'wide'): Scene => ({ kind: 'design', shape, pages: pages.map(([name, panels]) => ({ name, panels })) });

const FIRST = scene([['Flight', [panel('a', 'u0', 'Speed', 0), panel('b', 'u1', 'Power', 500)]], ['Combat', []]]);
const onPanel: DesignCommentOn = { what: 'panel', shape: 'wide', page: { at: 0, name: 'Flight' }, panel: { ref: 'u0', name: 'Speed', box: [0, 0, 200, 500] } };
const onPart: DesignCommentOn = { ...onPanel, what: 'part', part: { kind: 'gauge', name: 'Gauge: Speed', at: [0, 0, 12, 10], reads: 'ship.speed' } };

test('the same round gives the same place, again and again', () => {
  for (let i = 0; i < 3; i++) {
    assert.equal(locate(onPanel, FIRST)?.panel?.id, 'a');
    assert.deepEqual(locate(onPart, FIRST)?.part, SPEED);
  }
  assert.deepEqual(locate({ what: 'all' }, FIRST), { page: null });
  assert.deepEqual(locate({ what: 'page', page: { at: 1, name: 'Combat' } }, FIRST), { page: 1 });
});

test('a panel put in front moves every ref: the name finds it', () => {
  const s = scene([['Flight', [panel('n', 'u0', 'Fuel', 0), panel('a', 'u1', 'Speed', 300), panel('b', 'u2', 'Power', 500)]]]);
  assert.equal(locate(onPanel, s)?.panel?.id, 'a');
});

test('a renamed panel is known by its ref and what it holds', () => {
  const s = scene([['Flight', [panel('a', 'u0', 'Velocity', 300)]]]);
  assert.equal(locate(onPart, s)?.panel?.name, 'Velocity');
  assert.equal(locate(onPanel, s), null, 'renamed and moved: it could be any panel');
  assert.equal(locate(onPanel, scene([['Flight', [panel('a', 'u0', 'Velocity', 0)]]]))?.panel?.name, 'Velocity', 'only renamed');
});

test('of two alike the nearest one counts', () => {
  const s = scene([['Flight', [panel('far', 'u0', 'Speed', 800), panel('near', 'u1', 'Speed', 60)]]]);
  assert.equal(locate(onPanel, s)?.panel?.id, 'near');
});

test('on another page: found when there is one, and the page is said', () => {
  const s = scene([['Flight', []], ['Combat', [panel('a', 'u0', 'Speed', 0)]]]);
  const p = locate(onPart, s);
  assert.deepEqual([p?.page, p?.movedTo], [1, 'Combat']);
  assert.equal(locate(onPanel, scene([['Flight', []], ['Combat', [panel('a', 'u0', 'Speed', 0)]], ['Nav', [panel('c', 'u0', 'Speed', 0)]]])), null, 'two of them: which one is not known');
});

test('a page is known by its name, and by its place only when no page has the name', () => {
  const at = (pages: string[]) => locate({ what: 'page', page: { at: 0, name: 'Flight' } }, scene(pages.map((n) => [n, []])))?.page ?? null;
  assert.equal(at(['Combat', 'Flight']), 1);
  assert.equal(at(['Cruise', 'Combat']), 0, 'renamed');
  assert.equal(at([]), null);
  assert.equal(at(['Flight', 'Flight']), 0);
});

test('a part: by binding, by name, by place, in that order', () => {
  const at = (parts: ScenePart[]) => locate(onPart, scene([['Flight', [panel('a', 'u0', 'Speed', 0, parts)]]]))?.part;
  const moved = part('gauge', 'Gauge: Speed', [12, 10, 12, 10], 'ship.speed');
  assert.deepEqual(at([moved]), moved);
  const relabelled = part('gauge', 'Gauge: Now', [12, 0, 12, 10], 'ship.speed');
  assert.deepEqual(at([part('gauge', 'Gauge: Fuel', [0, 0, 12, 10], 'ship.fuel'), relabelled]), relabelled);
  const rebound = part('gauge', 'Gauge: Speed', [12, 0, 12, 10], 'ship.speed.max');
  assert.deepEqual(at([rebound]), rebound);
  const there = part('gauge', 'Gauge: Fuel', [2, 0, 12, 10], 'ship.fuel');
  assert.deepEqual(at([there]), there, 'half of it or more is the same place');
  assert.equal(at([part('gauge', 'Gauge: Fuel', [12, 0, 12, 10], 'ship.fuel')]), undefined);
  assert.equal(at([part('bar', 'Bar: Speed', [0, 0, 12, 10], 'ship.speed')]), undefined, 'another kind is another part');
  assert.equal(at([]), undefined);
});

test('of two alike, one taken away: never its neighbour as if nothing had happened', () => {
  // As drawn: two panels of the same ref and name, the comment on the lower one.
  const up = panel('p1', 'builtin-shields', 'Shields', 0);
  const down: ScenePanel = { ...panel('p2', 'builtin-shields', 'Shields', 300), box: [333, 500, 334, 500] };
  const was = scene([['Flight', [up, down]]]);
  const on: DesignCommentOn = { ...onPanel, panel: { ref: 'builtin-shields', name: 'Shields', box: down.box } };
  assert.equal(locate(on, was, was)?.panel?.id, 'p2');
  const only = (p: ScenePanel) => scene([['Flight', [p]]]);
  assert.equal(locate(on, only(up), was), null, 'the upper one stands where it stood');
  assert.deepEqual(locate(on, only(down), was), { page: 0, panel: down }, 'the upper one went');
  assert.equal(locate(on, only({ ...up, box: down.box }), was)?.perhaps, true, 'the upper one took its place');
  assert.equal(locate(on, only({ ...down, box: up.box }), was)?.perhaps, true, 'its own id, in the place of the other');
  // Both there, moved: the nearest, as before.
  assert.deepEqual(locate(on, scene([['Flight', [up, { ...down, box: [400, 500, 300, 500] }]]]), was)?.perhaps, undefined);
  // The comment's round is not kept any more: sure only where nothing moved.
  assert.equal(locate(on, only(up))?.perhaps, true);
  assert.equal(locate(on, only(down))?.perhaps, undefined);
  // The same for two parts of one panel.
  const twins = [SPEED, { ...SPEED, at: [0, 20, 12, 10] as ScenePart['at'] }];
  const both = scene([['Flight', [panel('a', 'u0', 'Speed', 0, twins)]]]);
  const second: DesignCommentOn = { ...onPart, part: { ...onPart.part!, at: [0, 20, 12, 10] } };
  assert.equal(locate(second, scene([['Flight', [panel('a', 'u0', 'Speed', 0, [SPEED])]]]), both), null);
});

test('one that was on the other page all along did not move there', () => {
  const was = scene([['Flight', [panel('a', 'u0', 'Speed', 0)]], ['Combat', [panel('b', 'u0', 'Speed', 0)]]]);
  assert.equal(locate(onPanel, scene([['Flight', []], ['Combat', [panel('b', 'u0', 'Speed', 0)]]]), was), null);
  assert.equal(locate(onPanel, scene([['Flight', []], ['Combat', [panel('a', 'u0', 'Speed', 0)]]]), FIRST)?.movedTo, 'Combat');
});

test('another reading in the same spot is only perhaps the part', () => {
  const now = (parts: ScenePart[], was: Scene | null = FIRST) => locate(onPart, scene([['Flight', [panel('a', 'u0', 'Speed', 0, parts)]]]), was);
  const fuel = part('gauge', 'Gauge: Fuel', [0, 0, 12, 10], 'ship.fuel');
  assert.equal(now([fuel, NOTE])?.perhaps, true);
  assert.equal(perhapsWords(3), 'Perhaps this one: it has changed since version 3.');
  assert.equal(now([part('gauge', 'Gauge: Now', [0, 0, 12, 10], 'ship.speed')])?.perhaps, undefined, 'another label, the same reading');
  assert.equal(now([part('gauge', 'Gauge: Speed', [4, 0, 12, 10], 'ship.speed')])?.perhaps, undefined, 'moved');
  // One that lay in that spot before is not the changed part.
  const was = scene([['Flight', [panel('a', 'u0', 'Speed', 0, [SPEED, fuel])]]]);
  assert.equal(now([fuel], was), null);
});

test('a panel of another name in the same place is only perhaps the panel', () => {
  const s = scene([['Flight', [panel('a', 'u0', 'Velocity', 0)]]]);
  assert.equal(locate(onPanel, s, FIRST)?.perhaps, true);
  assert.equal(locate(onPart, s, FIRST)?.perhaps, undefined, 'what it reads is still in it');
  // The next in the list moved up to its ref: it was there before.
  assert.equal(locate(onPanel, scene([['Flight', [{ ...panel('b', 'u0', 'Power', 0) }]]]), FIRST), null);
});

test('gone, and there again in a later round', () => {
  const without = scene([['Flight', [panel('b', 'u0', 'Power', 500)]]]);
  assert.equal(locate(onPanel, without), null);
  assert.equal(goneWords(onPart, 6), 'This part is not in version 6.');
  assert.equal(locate(onPanel, FIRST)?.panel?.id, 'a');
});

test('an area stays where it is, on its page and shape', () => {
  const on: DesignCommentOn = { what: 'area', shape: 'wide', page: { at: 0, name: 'Flight' }, area: [100, 100, 200, 200] };
  assert.deepEqual(locate(on, FIRST), { page: 0, area: [100, 100, 200, 200] });
  assert.equal(locate(on, { ...FIRST, shape: 'strip' }), null);
});

test('a box is whole thousandths inside the page, never too small', () => {
  assert.deepEqual(thousandths(0, 0, 1, 1), [0, 0, 1000, 1000]);
  assert.deepEqual(thousandths(0.9999, 0.5, 0.0001, 0.1, 10), [990, 500, 10, 100]);
  assert.deepEqual(thousandths(-0.2, 0.9, 0.5, 0.5), [0, 900, 300, 100]);
});

test('names are cut the same on both sides, and as the contract says', () => {
  const source = readFileSync(new URL('../src/lib/contract/designDrafts.ts', import.meta.url), 'utf8');
  assert.equal(Number(/MAX_PLACE_NAME = (\d+)/.exec(source)?.[1]), MAX_NAME_KEPT);
  assert.equal(keptName(`  a\n b ${'x'.repeat(80)}`).length, 60);
  const long = `Text: ${'word '.repeat(30)}`;
  const s = scene([['Flight', [panel('a', 'u0', 'Speed', 0, [part('text', keptName(long), [0, 0, 24, 4])])]]]);
  assert.ok(locate({ ...onPanel, what: 'part', part: { kind: 'text', name: long, at: [0, 20, 24, 4] } }, s)?.part);
});

test('the scene of a real design and of a panel of its own', () => {
  const l = loadLayouts({ doc: demoCockpitDoc(), state: 'ok' });
  const d = designsOf(l).designs[0]!;
  const read = (text: string) => {
    const r = buildPreview(JSON.parse(text));
    assert.ok(r.ok);
    return r.preview;
  };
  const s = sceneOf('design', read(exportDesign(d, '2.3.0', (id) => l.panels[id]?.panel ?? null, (id) => l.looks[id] ?? null).text), (ref) => panelFor(ref, {}));
  assert.equal(s.shape, d.hints.shape);
  assert.deepEqual(s.pages.map((p) => p.name), d.pages.map((p) => p.name));
  const own = s.pages[0]!.panels.find((p) => p.ref === 'u0')!;
  assert.ok(own.parts.length > 0, 'the panel the file carries');
  assert.ok(s.pages[0]!.panels.some((p) => p.ref!.startsWith('builtin-') && p.parts.length), 'and a ready-made one');
  for (const p of s.pages.flatMap((x) => x.panels)) assert.ok(p.box[0] + p.box[2] <= 1000 && p.box[1] + p.box[3] <= 1000);
  const one = sceneOf('panel', read(exportPanel(l.panels['panel-demo0001']!.panel, '2.3.0').text), () => null);
  const x = one.pages[0]!.panels[0]!;
  const on: DesignCommentOn = { what: 'part', panel: { ref: 'u0', name: 'Another name', box: [0, 0, 1000, 1000] }, part: x.parts[0]! };
  assert.deepEqual(locate(on, one)?.part, x.parts[0]);
  assert.equal(placeName(on, 'panel'), x.parts[0]!.name);
  assert.equal(placeName(onPart, 'design'), 'Gauge: Speed in Speed, page Flight');
  assert.equal(placeName({ what: 'page', page: { at: 0, name: 'Page 1' } }, 'overlay'), 'Page 1');
  assert.equal(placeName({ what: 'page', page: { at: 0, name: 'Flight' } }, 'design'), 'Page Flight');
  assert.deepEqual(sceneOf('look', read(exportDesign(d, '2.3.0', () => null, () => null).text), () => null).pages, []);
});
