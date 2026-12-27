// The Signals panel (builtin-signals, panels/foot.ts) and its place on the On foot design: squad
// signals large enough to hit in a fight, only emotes the game lists, on foot only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FULL_ACTIONS } from '../src/lib/contract/mock-actions.ts';
import { builtinDesignOf } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import type { ButtonEl, Element, Panel } from '../src/lib/designer/panel.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';

const ACTIONS = new Set(Object.values(FULL_ACTIONS).flat());
const SIGNALS = ['emote_point', 'emote_come', 'emote_wait', 'emote_agree', 'emote_disagree'];
const signals = BUILTIN_PANELS['builtin-signals'] as Panel;
/** Every element is a key: a layout as its keys. */
const keysOf = (els: readonly Element[]): ButtonEl[] => els.map((e) => (assert.equal(e.kind, 'button'), e as ButtonEl));
const layouts = (): [string, ButtonEl[]][] => [['default', keysOf(signals.elements)], ...Object.entries(signals.shapes ?? {}).map(([s, v]) => [s, keysOf(v!.elements)] as [string, ButtonEl[]])];

test('signals: on foot only, the same five emotes the game lists in every layout', () => {
  assert.ok(signals, 'builtin-signals exists');
  assert.equal(signals.name, 'Signals');
  assert.deepEqual(signals.needs?.context, ['foot']);
  for (const [shape, keys] of layouts()) {
    assert.deepEqual(keys.map((k) => k.action).sort(), [...SIGNALS].sort(), shape);
    for (const k of keys) assert.ok(ACTIONS.has(k.action), `${k.action} is not an action the game lists`);
  }
  // A strip and a column of its own, so neither squeezes the stacked layout.
  assert.ok(signals.shapes?.strip && signals.shapes?.column);
});

test('signals: no arrow, no direction word; each key named as the game names the emote', () => {
  const names: Record<string, string> = { emote_point: 'Point', emote_come: 'Come', emote_wait: 'Wait', emote_agree: 'Agree', emote_disagree: 'Disagree' };
  for (const [shape, keys] of layouts()) {
    for (const k of keys) {
      assert.equal(k.label, names[k.action], shape);
      assert.ok(!String(k.icon).startsWith('arrow-'), `${shape}: ${k.action} draws an arrow`);
      assert.doesNotMatch(k.label ?? '', /forward|left|right|stop|halt|advance/i);
    }
  }
});

test('signals: Point on top, Wait in the middle of the row and the column', () => {
  const at = (keys: ButtonEl[], a: string) => keys.find((k) => k.action === a)!.at;
  const [, stacked] = layouts()[0]!;
  assert.equal(at(stacked, 'emote_point')[1], 0);
  assert.equal(at(stacked, 'emote_point')[2], 24, 'across the whole top');
  const row = keysOf(signals.shapes!.strip!.elements);
  const byX = [...row].sort((a, b) => a.at[0] - b.at[0]).map((k) => k.action);
  assert.equal(byX[2], 'emote_wait');
  const col = keysOf(signals.shapes!.column!.elements);
  const byY = [...col].sort((a, b) => a.at[1] - b.at[1]).map((k) => k.action);
  assert.equal(byY[0], 'emote_point');
  assert.equal(byY[2], 'emote_wait');
});

test('On foot design: Signals on every shape, and nothing it had before left out', () => {
  const d = builtinDesignOf('builtin-design-on-foot')!;
  const p = d.pages[0]!;
  const key = p.panels.find((x) => x.panel === 'builtin-signals')!.id;
  const before: Record<string, string[]> = {
    strip: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'emotes', 'more'],
    wide: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'emotes', 'more'],
    desk: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn'],
    tall: ['line', 'vitals', 'actions', 'air', 'law'],
    column: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'emotes', 'more'],
  };
  for (const s of SHAPES) {
    const placed = (p.forms[s] ?? []).map((it) => it.p);
    assert.ok(placed.includes(key), `${s}: no Signals`);
    for (const k of before[s]!) assert.ok(placed.includes(k), `${s}: ${k} left out`);
    const line = p.forms[s]!.find((it) => it.p === 'line')!;
    assert.deepEqual([line.x, line.y, line.w, line.h], [0, 0, 24, 1], `${s}: the warning line moved`);
  }
});
