/** Game log watches: words and checks, what a design needs, and how a panel says one is missing. */
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { missingWatches, nextSlot, patternProblem, resultText, watchList, watchSlot } from '../src/lib/logWatches.ts';
import { mockSignals } from '../src/lib/contract/mock-signals.ts';
import { MISSING_WORD, isMissing, readSignal } from '../src/lib/designer/values.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { exportPanel } from '../src/lib/designer/share.ts';
import { signalsOf } from '../src/lib/designer/panel.ts';
import type { TelemetryLogWatches } from '../src/lib/contract/telemetry.ts';

const view = (slots: number[]): TelemetryLogWatches => ({ watches: slots.map((slot) => ({ slot, name: 'SECRET-NAME', pattern: 'SECRET-PATTERN', active_s: 10 })), max: 8, pattern_min: 4, pattern_max: 200, active_max_s: 3600 });
const sig = (watches: number[]) => mockSignals({ streaming: true, replay: false, t: 30, step: 'ship', lights: true, gear: false, shields: true, now: 1_798_000_000_000, seq: 1, watches });

test('which watches a design needs that this PC lacks', () => {
  assert.equal(watchSlot('game.log.watch3'), 3);
  assert.equal(watchSlot('game.log.watch3.count'), 3);
  assert.equal(watchSlot('game.log.watch33'), null);
  assert.equal(watchSlot('game.log.spawned'), null);
  assert.deepEqual(missingWatches(['game.log.watch4.active', 'game.log.watch1', 'game.log.watch4', 'ship.hull'], view([1]).watches), [4]);
  assert.equal(watchList([4]), 'watch 4');
  assert.equal(watchList([1, 3, 4]), 'watches 1, 3 and 4');
  assert.equal(nextSlot(view([1, 2, 4])), 3);
  assert.equal(nextSlot(view([1, 2, 3, 4, 5, 6, 7, 8])), null);
});

test('the checks of the form are those of Rust', () => {
  const v = view([]);
  for (const bad of ['', '***', 'a*b*c', 'a b c', 'x'.repeat(201)]) assert.ok(patternProblem(bad, v), bad);
  for (const ok of ['door', ' <Door> * open ', 'x'.repeat(200)]) assert.equal(patternProblem(ok, v), null, ok);
  const r = { found: true, matched: 3, first_ms: 1, last_ms: 2, lines: [] };
  assert.equal(resultText(r, () => '21:04'), 'Matched 3 lines, the last at 21:04.');
  assert.equal(resultText({ ...r, matched: 1 }, () => '21:04'), 'Matched 1 line, at 21:04.');
  assert.match(resultText({ ...r, matched: 0 }, () => ''), /no line/);
  assert.match(resultText({ ...r, found: false }, () => ''), /no Game\.log/);
});

test('a watch that is not set up says so in every one of its signals', () => {
  for (const id of ['game.log.watch3', 'game.log.watch3.count', 'game.log.watch3.since', 'game.log.watch3.active']) {
    const r = readSignal(sig([1]), id);
    assert.deepEqual(r, { t: 'no_watch' }, id);
    assert.ok(isMissing(r));
    assert.notEqual(readSignal(sig([3]), id).t, 'no_watch', id);
  }
  assert.equal(MISSING_WORD.no_watch, 'Needs a log watch');
  // No reader at all is "no data", not a missing watch.
  assert.deepEqual(readSignal(null, 'game.log.watch3'), { t: 'no_data' });
});

test('every log signal is plain, and only the fixed words are text', () => {
  const log = SIGNALS.filter((s) => s.id.startsWith('game.log.'));
  assert.equal(log.length, 84);
  assert.ok(log.every((s) => !s.identity && (s.since === 3 || s.id.startsWith('game.log.injuries'))));
  // The injuries' text is built from a fixed list of words too (TORSO T1 · L ARM T3).
  assert.deepEqual(log.filter((s) => s.kind.t === 'text').map((s) => s.id), ['game.log.last_event', 'game.log.injuries']);
  const v = sig([]).values;
  for (const s of log) assert.notEqual(v[s.id], null, `${s.id} has a mock value`);
});

test('a shared panel names a watch by its number and nothing more', () => {
  const p = BUILTIN_PANELS['builtin-log-watches']!;
  assert.equal(new Set(signalsOf(p).map(watchSlot)).size, 8);
  const text = JSON.stringify(exportPanel(p, '2.0.0'));
  assert.ok(text.includes('game.log.watch3') && !text.includes('pattern'));
  // The design and pack code never reads the watches.
  for (const f of ['share.ts', 'packItems.ts', 'layouts.ts']) assert.doesNotMatch(readFileSync(new URL(`../src/lib/designer/${f}`, import.meta.url), 'utf8'), /logWatch|log_watch/i, f);
  // The display window and paired devices cannot ask for them, nor for a test.
  assert.doesNotMatch(readFileSync(new URL('../src-tauri/display-commands.json', import.meta.url), 'utf8'), /log_watch/);
  assert.doesNotMatch(readFileSync(new URL('../src/lib/remote/transport.ts', import.meta.url), 'utf8'), /log_watch/);
});
