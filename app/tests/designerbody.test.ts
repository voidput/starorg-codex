// The body figure (lib/designer/body.ts, the `body` element) and the Body panel (builtin-body,
// panels/foot.ts) on the On foot design: the words it reads are the ones the Rust side writes, a part
// is toned only from what Game.log reported, and with Game.log off it says which switch. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { BODY_LINE, BODY_PARTS, BODY_SIGNALS, BODY_WORDS_SHARE, INJURY_TEXT_MAX, bodyOf, bodySpoken, fitBodyLines, lookOfTier, parseInjuries, partWords } from '../src/lib/designer/body.ts';
import { warnings } from '../src/lib/designer/builtins/_panels.ts';
import { PANEL_FORMAT, parsePanel, signalsOf, walk, type Element, type Panel } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { MISSING_WORD } from '../src/lib/designer/values.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';
import type { SignalWire, TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { builtinDesignOf } from '../src/lib/designer/builtins/designs.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { SHAPES } from '../src/lib/designer/shapes.ts';

const RUST = readFileSync(new URL('../../crates/starorg-telemetry/src/gamelog/injuries.rs', import.meta.url), 'utf8');
const MARKS = readFileSync(new URL('../../crates/starorg-telemetry/src/gamelog/tests_marks.rs', import.meta.url), 'utf8');
const answer = (values: Record<string, SignalWire>): TelemetrySignals => ({ version: 6, seq: 1, at_ms: 1, values: { 'game.link': { key: 'streaming', on: null, pending: false, caution: false }, ...values } as Record<string, SignalWire> });

test('body: reads the words injuries.rs writes, every part it names, its separator and the cap', () => {
  // `Part::short`, each word the figure must know.
  const fn = /pub fn short\(self\)[\s\S]*?\n {4}\}/.exec(RUST)![0];
  const words = [...fn.matchAll(/=> "([A-Z ]+)"/g)].map((m) => m[1]!);
  assert.deepEqual(words, ['HEAD', 'TORSO', 'L ARM', 'R ARM', 'L LEG', 'R LEG', 'OTHER']);
  for (const w of words) {
    const r = parseInjuries(`${w} T2`);
    assert.equal(Object.keys(r.parts).length + (r.other ? 1 : 0), 1, w);
  }
  assert.match(RUST, /format!\("\{part\} T\{t\}"\)/);
  assert.match(RUST, /\.join\(" · "\)/);
  // The Rust side's own test of the signal, read back.
  const said = /r\.get\("game\.log\.injuries"\),\s*Value::Text\("([^"]+)"\.into\(\)\)/.exec(MARKS)![1]!;
  assert.equal(said, 'TORSO T1 · R LEG T2');
  assert.deepEqual(parseInjuries(said), { parts: { torso: { tier: 1, look: 'danger' }, right_leg: { tier: 2, look: 'warn' } }, other: null });
  const def = signalDef('game.log.injuries')!;
  assert.deepEqual(def.kind, { t: 'text', maxChars: INJURY_TEXT_MAX });
});

test('body: a tier is the game\'s own pair of severities; an unknown word is skipped, never guessed', () => {
  assert.equal(lookOfTier(1), 'danger');
  assert.equal(lookOfTier(2), 'warn');
  assert.equal(lookOfTier(3), 'minor');
  assert.equal(lookOfTier(null), 'warn', 'a severity the app does not know warns');
  const r = parseInjuries('HEAD · L ARM T3 · KNEE T1 · OTHER T2 · TORSO T1 · HEAD T3');
  assert.deepEqual(r.parts, { head: { tier: null, look: 'warn' }, left_arm: { tier: 3, look: 'minor' }, torso: { tier: 1, look: 'danger' } });
  assert.deepEqual(r.other, { tier: 2, look: 'warn' });
  // At the cap the last word may be cut ("R LEG T" or "R LEG"): it is left out, not drawn wrong.
  const full = 'TORSO T1 · HEAD T1 · L ARM T2 · R ARM T2 · L LEG T3 · OTHER T3 · R LEG T3';
  const cut = full.slice(0, INJURY_TEXT_MAX);
  assert.equal(cut.length, INJURY_TEXT_MAX);
  const p = parseInjuries(cut);
  assert.equal(p.parts.right_leg, undefined);
  assert.deepEqual(Object.keys(p.parts).sort(), ['head', 'left_arm', 'left_leg', 'right_arm', 'torso']);
});

test('body: tones from Game.log only; none reported is said; off says which switch', () => {
  const foot = bodyOf(mockSignals({ streaming: true, replay: false, t: 3, step: 'foot', lights: true, gear: false, shields: true, now: 1, seq: 1 }));
  assert.equal(foot.t, 'body');
  if (foot.t !== 'body') return;
  assert.deepEqual(Object.keys(foot.parts).sort(), ['left_arm', 'torso']);
  assert.equal(foot.unnamed, 0);
  assert.match(bodySpoken(foot), /^Injuries last reported: torso severe, tier 1; left arm minor, tier 3$/);
  // None: the words read N/A, the count 0.
  const none = bodyOf(answer({ 'game.log.injuries': { special: 'na' }, 'game.log.injuries.count': 0 }));
  assert.deepEqual(none, { t: 'body', parts: {}, other: null, count: 0, unnamed: 0 });
  assert.equal(bodySpoken(none), 'No injury reported');
  // Counted but not in the words: said as such, never drawn on a part.
  const more = bodyOf(answer({ 'game.log.injuries': 'TORSO T2', 'game.log.injuries.count': 3 }));
  assert.ok(more.t === 'body' && more.unnamed === 2);
  assert.match(bodySpoken(more), /2 more not named/);
  // Game.log reading off: no data under game.log.* while frames come in.
  const off = bodyOf(answer({ 'game.log.injuries': null, 'game.log.injuries.count': null }));
  assert.deepEqual(off, { t: 'missing', r: { t: 'needs_log' } });
  assert.equal(MISSING_WORD.needs_log, 'Turn on Read Game.log events');
  // The game gone: N/A, not "none".
  assert.equal(bodyOf(answer({ 'game.log.injuries': { special: 'na' }, 'game.log.injuries.count': { special: 'na' } })).t, 'missing');
  assert.deepEqual(BODY_PARTS, ['head', 'torso', 'left_arm', 'right_arm', 'left_leg', 'right_leg']);
});

test('body element: no fields of its own, reads its fixed source, a file cannot point it elsewhere', () => {
  const r = parsePanel({ format: PANEL_FORMAT, version: 1, name: 'B', size: { default: [6, 5] }, elements: [{ kind: 'body', at: [0, 0, 24, 24], size: 'l' }] });
  assert.ok(r.ok);
  if (!r.ok) return;
  assert.deepEqual(r.issues, []);
  assert.deepEqual(r.panel.elements, [{ kind: 'body', at: [0, 0, 24, 24], size: 'l' }]);
  assert.deepEqual(signalsOf(r.panel).sort(), [...BODY_SIGNALS].sort());
  const odd = parsePanel({ format: PANEL_FORMAT, version: 1, name: 'B', size: { default: [6, 5] }, elements: [{ kind: 'body', at: [0, 0, 24, 24], signal: 'actor.health' }] });
  assert.ok(odd.ok);
  if (odd.ok) assert.deepEqual(odd.panel.elements, [{ kind: 'body', at: [0, 0, 24, 24] }]);
});

const body = BUILTIN_PANELS['builtin-body'] as Panel;
const layouts = (): [string, readonly Element[]][] => [['default', body.elements], ...Object.entries(body.shapes ?? {}).map(([s, v]) => [s, v!.elements] as [string, readonly Element[]])];

test('Body panel: the figure, health, oxygen and the worst body alert in every layout', () => {
  assert.ok(body, 'builtin-body exists');
  assert.equal(body.name, 'Body');
  for (const [shape, els] of layouts()) {
    const kinds: string[] = [];
    const signals = new Set<string>();
    walk(els, '', (e) => {
      kinds.push(e.kind);
      if ('signal' in e && typeof e.signal === 'string') signals.add(e.signal);
    });
    assert.equal(kinds.filter((k) => k === 'body').length, 1, shape);
    assert.ok(signals.has('actor.health') && signals.has('actor.oxygen'), shape);
    const ids = signalsOf({ ...body, elements: els as Panel['elements'], shapes: undefined });
    for (const id of ['alert.health_low', 'alert.oxygen_low', 'alert.unbreathable', ...BODY_SIGNALS]) assert.ok(ids.includes(id), `${shape}: ${id}`);
    // Only the body's own alerts: nothing about a ship.
    for (const id of ids) assert.ok(!id.startsWith('ship.') && !id.startsWith('control.'), `${shape}: ${id}`);
  }
  assert.ok(body.shapes?.strip && body.shapes?.tall && body.shapes?.column);
});

test('Body panel: every layout fills the whole 24 by 24 grid, no row left empty', () => {
  for (const [shape, els] of layouts()) {
    const cells = new Set<number>();
    for (const e of els) {
      const [x, y, w, h] = e.at;
      for (let i = x; i < x + w; i++) for (let j = y; j < y + h; j++) {
        assert.ok(!cells.has(j * 24 + i), `${shape}: ${i},${j} twice`);
        cells.add(j * 24 + i);
      }
    }
    assert.equal(cells.size, 576, shape);
  }
});

test('Body panel: each body alert reads as the warning line says it, one message each', () => {
  // alert id -> words, from every banner item that names alerts.
  const said = (els: readonly Element[]): Map<string, string> => {
    const out = new Map<string, string>();
    walk(els, '', (e) => {
      if (e.kind !== 'banner') return;
      for (const it of e.items) {
        const w = it.when as { signal?: string; any?: { signal?: string }[] };
        for (const r of w.any ?? [w]) if (r.signal?.startsWith('alert.') && r.signal !== 'alert.active.severity') out.set(r.signal, it.text);
      }
    });
    return out;
  };
  const line = said([warnings([0, 0, 24, 24])]);
  const mine = said(body.elements);
  assert.ok(mine.size >= 14, `${mine.size} body alerts`);
  for (const [id, text] of mine) assert.equal(text, line.get(id), id);
  assert.equal(mine.get('alert.body_cold_critical'), 'Freezing: get to shelter');
  assert.equal(mine.get('alert.body_hot_critical'), 'Overheating: get to shelter');
});

test('body: too small for tiers, each injured part is listed as words in its tone', () => {
  const b = bodyOf(answer({ 'game.log.injuries': 'TORSO T1 · L ARM T3', 'game.log.injuries.count': 2 }));
  assert.deepEqual(partWords(b), [
    { text: 'Torso T1', look: 'danger' },
    { text: 'L arm T3', look: 'minor' },
  ]);
  assert.deepEqual(partWords(bodyOf(null)), []);
});

test('On foot design: Body joins the vitals on every shape, nothing it had left out', () => {
  // Its Body is the figure alone: the large vitals beside it already show health and oxygen.
  assert.deepEqual(BUILTIN_PANELS['builtin-body-figure']!.elements.map((e) => e.kind), ['body', 'stack']);
  const d = builtinDesignOf('builtin-design-on-foot')!;
  const p = d.pages[0]!;
  const key = (id: string) => p.panels.find((x) => x.panel === id)!.id;
  const had: Record<string, string[]> = {
    strip: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'signals', 'emotes', 'more'],
    wide: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'signals', 'emotes', 'more'],
    desk: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'signals'],
    tall: ['line', 'vitals', 'actions', 'air', 'law', 'signals'],
    column: ['line', 'vitals', 'actions', 'air', 'law', 'contract', 'warn', 'signals', 'emotes', 'more'],
  };
  assert.equal(key('builtin-vitals-large'), 'vitals', 'the large vitals stay');
  for (const s of SHAPES) {
    const placed = (p.forms[s] ?? []).map((it) => it.p);
    assert.ok(placed.includes(key('builtin-body-figure')), `${s}: no Body`);
    for (const k of had[s]!) assert.ok(placed.includes(k), `${s}: ${k} left out`);
    const at = (k: string) => p.forms[s]!.find((it) => it.p === k)!;
    // Beside the vitals, on their row; on the strip it stands taller, beside the warnings too.
    assert.equal(at(key('builtin-body-figure')).y, at('vitals').y, s);
    assert.ok(at(key('builtin-body-figure')).h >= at('vitals').h, s);
  }
});

test('the words under the figure: whole rows only, the rest counted, nothing when no row fits', () => {
  const more = (n: number) => `+${n} more`;
  const five = ['Torso T1', 'L arm T3', 'R leg T2', 'Head T1', 'Other T2'];
  // 200 px at 14 px: 45 % of it holds 4 rows of 18.9 px.
  assert.deepEqual(fitBodyLines(five, 200, 14, more), ['Torso T1', 'L arm T3', 'R leg T2', '+2 more']);
  assert.deepEqual(fitBodyLines(five.slice(0, 2), 200, 14, more), ['Torso T1', 'L arm T3']);
  assert.deepEqual(fitBodyLines(five, 60, 14, more), ['+5 more']);
  assert.deepEqual(fitBodyLines(five, 40, 14, more), []);
  assert.deepEqual(fitBodyLines(five, 0, 14, more), []);
  for (let h = 0; h <= 400; h += 7) {
    const got = fitBodyLines(five, h, 13, more);
    assert.ok(got.length * 13 * BODY_LINE + 4 <= h * BODY_WORDS_SHARE || got.length === 0, `${h}`);
  }
});
