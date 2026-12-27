// The instruments (lib/designer/instruments.ts; docs/plans/specs/v2-panel-designer.md, step U7):
// scales, layouts, goals, messages, the clock, and distances in short words.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { agoText, bannerFit, bannerOf, chartRange, clockText, dialAngle, levelsLayout, marksOn, progressOf, sampleHistory, scaleOf, stepsLayout, ticksOf, toneBands } from '../src/lib/designer/instruments.ts';
import { MAX_BANNERS, MAX_CHART_LINES, MAX_LEVELS, MAX_MARKS, MAX_SHIP_MARKS, MAX_STEPS, PANEL_FORMAT, parsePanel } from '../src/lib/designer/panel.ts';
import { signalDef } from '../src/lib/designer/signals.ts';
import { distanceText, formatNumber, type Reading } from '../src/lib/designer/values.ts';

const num = (v: number): Reading => ({ t: 'number', v }) as Reading;

test('scales: a signal\'s own ends, else the usual ones for its unit; round ticks; both ends stay in order', () => {
  assert.deepEqual(scaleOf(signalDef('ship.speed'), 0, 1200), [0, 1200]);
  const [lo, hi] = scaleOf(signalDef('ship.speed'), 5, 5);
  assert.ok(hi > lo);
  const t = ticksOf(0, 1200, 6);
  assert.equal(t.step, 200);
  assert.deepEqual(t.major, [0, 200, 400, 600, 800, 1000, 1200]);
  assert.ok(ticksOf(-1e9, 1e9, 6).major.length < 20);
  assert.equal(dialAngle(-50, 0, 100), -135);
  assert.equal(dialAngle(500, 0, 100), 135);
});

test('tone bands and limits stay on the scale', () => {
  assert.deepEqual(toneBands([{ above: 9, tone: 'danger' }, { above: 6, tone: 'warn' }], 0, 12), [{ from: 6, to: 9, tone: 'warn' }, { from: 9, to: 12, tone: 'danger' }]);
  assert.deepEqual(marksOn([{ at: -1 }, { at: 5 }, { at: 99 }], 0, 10), [{ at: 5 }]);
});

test('levels and steps: every size gives a layout; the names stay readable or the current one is said', () => {
  for (const style of ['nested', 'row', 'columns'] as const) for (const n of [2, 4, 6]) for (const [w, h] of [[80, 60], [200, 200], [900, 120], [120, 900], [1200, 900]] as const) {
    const l = levelsLayout({ style, w, h, n, name: 8, value: 4, px: 15 });
    if ('px' in l) assert.ok(l.px >= 9, `${style} ${n} ${w}x${h}`);
    if (l.mode === 'nested' || l.mode === 'legend') assert.ok(l.stroke > 0 && l.d <= Math.max(w, h));
  }
  // A list is never higher than its cell: a line, its bar and the gaps, as instruments.css draws them.
  for (const n of [2, 3, 4, 5, 6]) for (const h of [60, 90, 120, 141, 165, 205, 400]) for (const w of [120, 314, 358]) {
    const l = levelsLayout({ style: 'columns', w, h, n, name: 8, value: 4, px: 14 });
    if (l.mode !== 'list' || l.px === 9) continue;
    const row = 1.15 * l.px + (l.bars ? 4 + Math.min(18, Math.max(6, 0.9 * l.px)) : 0);
    assert.ok(row * n + 0.28 * l.px * (n - 1) <= h + 0.01, `${n} rows of ${l.px}px in ${w}x${h}`);
  }
  // The reserves on the ready-made overlays: five bars, all of them drawn, in type one can read.
  const reserves = levelsLayout({ style: 'columns', w: 314, h: 165, n: 5, name: 8, value: 4, px: 14 });
  assert.ok(reserves.mode === 'list' && reserves.bars && reserves.px >= 12, JSON.stringify(reserves));
  assert.equal(stepsLayout({ w: 900, h: 60, n: 6, longest: 6, px: 15 }).dir, 'row');
  assert.equal(stepsLayout({ w: 120, h: 600, n: 6, longest: 6, px: 15 }).dir, 'column');
  assert.equal(stepsLayout({ w: 90, h: 40, n: 8, longest: 10, px: 15 }).dir, 'pips');
});

test('progress: its own range, a number or a signal as the goal; no goal, no share', () => {
  const now = 1_000_000;
  const p = (o: object) => progressOf({ r: num(2), def: signalDef('mission.tracked.objectives_done'), now, ...o });
  assert.equal(progressOf({ r: num(0.5), def: signalDef('ship.quantum.progress'), now }).share, 0.5);
  assert.equal(p({ goalReading: num(4) }).share, 0.5);
  assert.equal(p({ goalReading: { t: 'no_data' } }).share, null);
  assert.equal(p({}).share, null);
  assert.deepEqual([p({ goal: 2 }).done, p({ goal: 1 }).share], [true, 1]);
  assert.equal(p({ goal: 4, time: num(now + 61_000), timeDef: signalDef('mission.tracked.ends_at') }).left, 61);
});

test('a banner shows the first that holds; nothing known is not "all clear"', () => {
  const items = [{ when: { signal: 'alert.missile_incoming', is: true }, text: 'Missile' }, { when: { signal: 'game.running', is: true }, text: 'Running' }] as never;
  assert.equal(bannerOf(items, { 'game.running': true } as never, null).t, 'on');
  assert.equal(bannerOf(items, {}, null).t, 'missing');
  assert.ok(bannerFit({ w: 60, h: 20, text: 'x'.repeat(40), note: true }).px >= 11);
  assert.ok(bannerFit({ w: 4000, h: 4000, text: 'A', note: false }).px <= 120);
  assert.equal(bannerFit({ w: 2500, h: 50, text: 'Missile inbound', note: false, line: { goal: 58, caps: true } }).px, 58, 'a line across a page fills its height with capitals');
  assert.equal(bannerFit({ w: 2500, h: 50, text: 'Missile inbound', note: false, line: { goal: 90, caps: false } }).px, 45, 'small letters keep inside it');
});

test('clock, chart and history', () => {
  assert.equal(clockText(0, 'utc', true), '00:00:00');
  assert.equal(clockText(NaN, 'utc', true), 'N/A');
  assert.deepEqual(chartRange([], undefined, undefined), [0, 1]);
  assert.deepEqual(chartRange([0.2], signalDef('ship.hull'), undefined), [0, 1]);
  const [lo, hi] = chartRange([5, 5, null, NaN], signalDef('ship.g'), undefined);
  assert.ok(lo < hi);
  assert.equal(agoText(0), 'now');
  const s = sampleHistory(['ship.hull'], 1e6, () => 0.4);
  assert.equal(s.series['ship.hull']!.at(-1), 0.4);
});

test('distances: metres to 10 km, then three figures; nothing in between', () => {
  assert.deepEqual([0, 950, 9_999, 9_999.6, 10_000, 123_456, 999_999, 1e6, 2.346e7, 4.2e10, -25_000].map(distanceText), ['0 m', '950 m', '9,999 m', '10.0 km', '10.0 km', '123 km', '1,000 km', '1,000 km', '23.5 Mm', '42.0 Gm', '-25.0 km']);
  const alt = signalDef('ship.altitude');
  assert.equal(formatNumber(8_200, alt, undefined), '8,200 m');
  assert.equal(formatNumber(123_456_789, undefined, 'int'), '123M');
  for (let e = 0; e < 14; e += 0.013) assert.ok(distanceText(10 ** e).length <= 9, String(10 ** e));
});

test('hostile instruments: a thousand of everything is cut to its cap, and junk is dropped', () => {
  const many = (v: object) => Array.from({ length: 1000 }, () => v);
  const w = { signal: 'game.running', is: true };
  const r = parsePanel({ format: PANEL_FORMAT, version: 1, name: 'H', size: { default: [8, 6], min: [6, 4], max: [24, 12] }, elements: [
    { kind: 'levels', at: [0, 0, 6, 6], items: many({ signal: 'ship.hull', label: '<b>x' }), style: 'url(x)' },
    { kind: 'dial', at: [6, 0, 6, 6], signal: 'ship.g', min: 1e99, max: 'x', marks: many({ at: 1 }) },
    { kind: 'steps', at: [12, 0, 6, 6], steps: many({ label: 'a', when: w }) },
    { kind: 'chart', at: [18, 0, 6, 6], items: many({ signal: 'ship.shield' }), window_s: 1e12 },
    { kind: 'banner', at: [0, 6, 6, 6], items: many({ text: 'a', when: w }) },
    { kind: 'ship', at: [6, 6, 6, 6], signal: 'ship.shield.faces', marks: many({ signal: 'ship.lamp.prox' }) },
    { kind: 'progress', at: [12, 6, 6, 6], signal: 'ship.quantum.progress', goal_signal: 'identity.balance' },
  ] });
  assert.ok(r.ok);
  const e = r.panel.elements as unknown as Record<string, unknown[]>[];
  const by = (k: string) => e.find((x) => (x.kind as unknown as string) === k);
  assert.ok((by('levels')?.items?.length ?? 0) <= MAX_LEVELS);
  assert.ok((by('dial')?.marks?.length ?? 0) <= MAX_MARKS);
  assert.ok((by('steps')?.steps?.length ?? 0) <= MAX_STEPS);
  assert.ok((by('chart')?.items?.length ?? 0) <= MAX_CHART_LINES);
  assert.ok((by('banner')?.items?.length ?? 0) <= MAX_BANNERS);
  assert.ok((by('ship')?.marks?.length ?? 0) <= MAX_SHIP_MARKS);
  // An identity value is reported, and never read for a panel: no goal, no share.
  assert.ok(JSON.stringify(r.identity).includes('identity.balance'));
});
