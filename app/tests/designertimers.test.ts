// The Timers part and the "Light at a place" part (lib/designer/timersPart.ts, daylightPart.ts):
// their words, the countdown, and when they draw nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { TelemetrySignals } from '../src/lib/contract/telemetry.ts';
import { mockTimers } from '../src/lib/contract/mock-signals.ts';
import { HANGAR_NAME, TIMERS_EMPTY, timerWord, timersFit, timersGone, timersMissingText, timersMore, timersOf } from '../src/lib/designer/timersPart.ts';
import { daylightGone, daylightOf } from '../src/lib/designer/daylightPart.ts';
import { PANEL_FORMAT, parsePanel, signalsOf } from '../src/lib/designer/panel.ts';
import { BUILTIN_PANELS } from '../src/lib/designer/builtins/index.ts';
import { SIGNALS } from '../src/lib/designer/signals.ts';

const NOW = 1_790_000_000_000;
const MIN = 60_000;
const sig = (values: Record<string, unknown>): TelemetrySignals => ({ version: 7, seq: 1, at_ms: NOW, values }) as TelemetrySignals;
const st = (key: string) => ({ key, on: null, pending: false, caution: false });
const NA = { special: 'na' };

test('each state in the Timers page\'s words, the time left as a clock', () => {
  assert.deepEqual(timerWord('open', NOW + 41 * MIN + 7_000, NOW), { word: 'Open, closes in 41:07' });
  assert.deepEqual(timerWord('closed', NOW + 72 * MIN + 9_000, NOW), { word: 'Closed, opens in 1:12:09', tone: 'dim' });
  assert.deepEqual(timerWord('running', NOW + 25 * MIN + 12_000, NOW), { word: '25:12 left' });
  // Past its end before the app says so: already ready, never a negative time.
  assert.deepEqual(timerWord('running', NOW - 1, NOW), { word: 'Ready' });
  assert.deepEqual(timerWord('ready', NOW - MIN, NOW), { word: 'Ready' });
  assert.deepEqual(timerWord('imploded', NOW - MIN, NOW), { word: 'Imploded', tone: 'warn' });
});

test('it counts down by the clock between two answers', () => {
  const v = sig(mockTimers(NOW));
  const at = (t: number) => {
    const x = timersOf(v, t);
    return x.t === 'list' ? x.rows.map((r) => `${r.name}: ${r.word}`) : x.t;
  };
  assert.deepEqual(at(NOW), ['Carinite Mine Hole: Imploded', 'Ruin Green Keycard Printer (Crypt): 12:05 left', 'Own countdown, 45 min: 38:00 left', `${HANGAR_NAME}: Open, closes in 41:07`]);
  assert.deepEqual(at(NOW + 65_000)[1], 'Ruin Green Keycard Printer (Crypt): 11:00 left');
});

test('rows at most, the hangars left out on request, and how many more', () => {
  const v = sig(mockTimers(NOW));
  const two = timersOf(v, NOW, { rows: 2 });
  assert.equal(two.t === 'list' && two.rows.length, 2);
  const started = timersOf(v, NOW, { started: true });
  assert.ok(started.t === 'list' && !started.rows.some((r) => r.name === HANGAR_NAME));
  assert.equal(timersMore(v, 2, false), 2);
  assert.equal(timersMore(v, 3, true), 0);
  const fit = timersFit({ w: 300, h: 40, px: 14, rows: started.t === 'list' ? started.rows : [] });
  assert.ok(fit.shown >= 1 && fit.shown < 3 && fit.px >= 11, JSON.stringify(fit));
  assert.equal(timersFit({ w: 600, h: 400, px: 14, rows: started.t === 'list' ? started.rows : [] }).shown, 3);
});

test('nothing started, or the timers not read: words where it is seen, nothing over the game', () => {
  const none = sig({ ...mockTimers(NOW), 'timers.count': 0, ...Object.fromEntries([1, 2, 3, 4, 5, 6].flatMap((i) => ['name', 'state', 'at'].map((f) => [`timers.next${i}.${f}`, NA]))) });
  assert.equal(timersOf(none, NOW).t, 'list', 'the hangars are always there');
  assert.equal(timersOf(none, NOW, { started: true }).t, 'none');
  assert.ok(TIMERS_EMPTY.includes('Timers page'));
  assert.equal(timersGone(none, NOW, true, false), false, 'in the editor and on a cockpit it says so');
  assert.equal(timersGone(none, NOW, true, true), true, 'over the game it draws nothing');
  assert.equal(timersGone(none, NOW, false, true), false, 'the hangars are something to show');
  const unread = timersOf(sig({}), NOW);
  assert.equal(unread.t, 'missing');
  assert.equal(timersGone(sig({}), NOW, false, true), true);
  assert.equal(timersMissingText({ t: 'na' }), 'The timers cannot be read. See the Timers page');
  assert.equal(timersMissingText({ t: 'no_data' }), 'Timers not read yet');
});

test('a mock answer has the timers with no stream, and never a name the player typed', () => {
  const v = mockTimers(NOW);
  for (const d of SIGNALS.filter((s) => s.family === 'timers')) assert.ok(d.id in v, d.id);
  assert.ok(!Object.values(v).some((x) => typeof x === 'string' && !/^(Carinite|Ruin|Own countdown)/.test(x)));
});

const LIGHT = { 'nav.step': st('fly'), 'nav.dest': 'Mock Farmstead', 'nav.dest.body': 'Mock Moon', 'nav.sun': st('light'), 'nav.sun.set': NOW + 36 * MIN, 'nav.sun.rise': NOW + 100 * MIN, 'nav.sun.day': 8928 };

test('light: how long it lasts; night: how long until sunrise; the bar marks the lit hours', () => {
  const v = daylightOf(sig(LIGHT), NOW);
  assert.equal(v.t, 'light');
  if (v.t !== 'light') return;
  assert.equal(v.head, 'Light, 36 min left');
  assert.equal(v.place, 'Mock Farmstead, Mock Moon');
  assert.equal(v.hours, 2.5);
  // Lit now until sunset, dark for 64 minutes, then lit to the bar's end.
  assert.equal(v.lit[0]![0], 0);
  assert.ok(Math.abs(v.lit[0]![1] - (36 * MIN) / (8928 * 1000)) < 1e-9);
  assert.ok(Math.abs(v.lit[1]![0] - (100 * MIN) / (8928 * 1000)) < 1e-9);
  assert.equal(v.lit.at(-1)![1], 1);
  // Past the sunset the answer had: night, counted to the next sunrise.
  const later = daylightOf(sig(LIGHT), NOW + 28 * MIN + 1);
  assert.equal(later.t === 'light' && later.head, 'Light, 7 min left');
  const night = daylightOf(sig(LIGHT), NOW + 36 * MIN + 1000);
  assert.equal(night.t === 'light' && night.head, 'Night, 1 h 3 min until sunrise');
  assert.equal(night.t === 'light' && night.light, false);
  // A whole day on: the same again.
  assert.equal((daylightOf(sig(LIGHT), NOW + 8928 * 1000) as { head: string }).head, 'Light, 36 min left');
});

test('no destination, no turn, hidden: words; over the game it draws nothing without a destination', () => {
  assert.deepEqual(daylightOf(sig({ ...LIGHT, 'nav.dest': NA }), NOW), { t: 'words', head: 'Pick a destination', note: 'On the Navigation page of the app' });
  assert.deepEqual(daylightOf(sig({ ...LIGHT, 'nav.sun': NA }), NOW), { t: 'words', head: 'No day and night here', note: 'Mock Farmstead, Mock Moon' });
  const pole = daylightOf(sig({ ...LIGHT, 'nav.sun.rise': NA, 'nav.sun.set': NA }), NOW);
  assert.equal(pole.t === 'light' && pole.head, 'Always light');
  // Not shown on this screen: the answer has no nav.* at all.
  assert.deepEqual(daylightOf(sig({}), NOW), { t: 'missing', r: { t: 'hidden' } });
  assert.equal(daylightGone(sig({ ...LIGHT, 'nav.dest': NA }), true), true);
  assert.equal(daylightGone(sig({}), true), true, 'hidden: nothing over the game');
  assert.equal(daylightGone(sig(LIGHT), true), false);
  assert.equal(daylightGone(sig({}), false), false, 'its Preview and the cockpit say why');
});

test('the parts read only their own signals; the built-in panels parse clean', () => {
  const p = (el: object) => {
    const r = parsePanel({ format: PANEL_FORMAT, version: 1, name: 'x', size: { default: [8, 4], min: [4, 2], max: [16, 8] }, elements: [el] });
    assert.ok(r.ok && r.issues.length === 0 && r.identity.length === 0, JSON.stringify(r));
    return r.ok ? r.panel : null;
  };
  const timers = signalsOf(p({ kind: 'timers', at: [0, 0, 24, 24], rows: 5 })!);
  assert.ok(timers.every((s) => s.startsWith('timers.')));
  assert.equal(timers.length, 21);
  // More rows than there are timers is refused.
  const big = parsePanel({ format: PANEL_FORMAT, version: 1, name: 'x', size: { default: [8, 4], min: [4, 2], max: [16, 8] }, elements: [{ kind: 'timers', at: [0, 0, 24, 24], rows: 9 }] });
  assert.ok(big.ok && big.issues.length === 1 && !('rows' in big.panel.elements[0]!));
  const light = signalsOf(p({ kind: 'daylight', at: [0, 0, 24, 24] })!);
  assert.ok(light.every((s) => s.startsWith('nav.')) && light.includes('nav.sun.set'));
  for (const id of ['builtin-timers', 'builtin-timers-started', 'builtin-nav-light']) assert.ok(BUILTIN_PANELS[id], id);
});
