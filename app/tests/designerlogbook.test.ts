import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { MissionRun, TelemetryStint } from '../src/lib/contract/telemetry.ts';
import { NO_READER, cooldownWord, logFit, logView, logbookOf, sampleLog, sessionsOf, spokenLog, stepText, type LogView, type Logbook } from '../src/lib/designer/logbookPart.ts';
import { LOG_LISTS, parsePanel } from '../src/lib/designer/panel.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';

const NOW = Date.UTC(2026, 11, 30, 18, 0);
const MIN = 60_000;
const log = sampleLog(NOW);
const view = (of: Parameters<typeof logView>[0], l: Logbook | null = log, names = true) => logView(of, l, NOW, names, 'UTC');
const rows = (v: LogView) => {
  assert.equal(v.t, 'list', v.t === 'words' ? v.text : '');
  return (v as Extract<LogView, { t: 'list' }>).rows;
};
const stint = (o: Partial<TelemetryStint>): TelemetryStint => ({ channel: 'LIVE', build: null, shard: 'x', shard_short: null, region_code: null, region: null, log_started: 'a', joined_ms: 0, left_ms: 1, left_reason: 'leave', uptime_s: null, systems: [], disconnects: 0, dropped: false, ...o });
const run = (ended_ms: number | null, result: MissionRun['result'] = 'complete'): MissionRun => ({ key: 'k', contract: null, title: null, mission_type: null, accepted_ms: null, ended_ms, dur_s: null, result, shared: false });

test('the steps carry a word and a sign each, in the order the log named them', () => {
  const v = view('steps');
  assert.deepEqual(rows(v).map((r) => [r.mark, r.name, r.cells[0]]), [
    ['done', 'Collect the spare parts', 'Done'],
    ['now', 'Restart the coolant pumps', 'Now'],
    ['open', 'Deliver 8 SCU to the depot', 'Open'],
  ]);
  assert.equal(v.t === 'list' && v.sum, '1 of 3 done');
  assert.match(spokenLog(v), /Restart the coolant pumps: Now/);
});

test('the objective of now joins the steps once, whatever its count says', () => {
  const c = log.contracts![0]!;
  const w = (objective: string | null, steps = c.steps) => rows(view('steps', { ...log, contracts: [{ ...c, objective, steps }] }));
  assert.equal(w('Deliver 3/8 SCU to the depot').length, 3);
  assert.equal(w('Deliver 3/8 SCU to the depot')[2]!.name, 'Deliver 3/8 SCU to the depot');
  assert.deepEqual(w('Go back', []).map((r) => [r.name, r.cells[0]]), [['Go back', 'Now']]);
  assert.equal(stepText('Deliver 0/566 SCU: '), 'Deliver 566 SCU');
  assert.equal(stepText('Deliver 10/20 SCU'), 'Deliver 10/20 SCU');
});

test('what is not known is said in words, never as 0', () => {
  const none = (o: Partial<Logbook>) => ({ ...log, ...o });
  const text = (v: LogView) => (v.t === 'words' ? v.text : 'a list');
  assert.equal(text(view('steps', null)), 'Reading');
  assert.equal(text(view('steps', none({ contracts: null }))), NO_READER);
  assert.equal(text(view('steps', none({ contracts: [] }))), 'No contract followed');
  assert.equal(text(view('steps', none({ contracts: [{ ...log.contracts![0]!, followed: null }] }))), 'The game does not say which contract it follows');
  assert.equal(text(view('steps', none({ contracts: [{ ...log.contracts![0]!, objective: null, steps: [] }] }))), 'This contract lists no steps');
  assert.equal(text(view('cooldowns', none({ cooldowns: [] }))), 'No cooldown running');
  assert.equal(text(view('sessions', none({ stints: [] }))), 'No earlier session kept yet');
  assert.equal(text(view('totals', none({ stints: [], runs: [], usage: null }))), 'Nothing counted yet');
  assert.match(text(view('contracts', none({ off: { missions: 'Missions', sessions: null } }))), /^Turn on "Missions" in Settings/);
  // A contract without steps or a limit: a dash, not "0 of 0".
  assert.deepEqual(rows(view('contracts')).map((r) => r.cells), [['19:41', '1 of 3'], [null, '1 of 2'], [null, null]]);
  // No contract history: no column of zeros.
  const v = view('sessions', none({ runs: null }));
  assert.deepEqual(v.t === 'list' && v.head, ['Session', 'Played', 'Drops']);
});

test('a cooldown says how sure its time is', () => {
  const w = (e: number | null, l: number | null) => cooldownWord({ earliest: e === null ? null : NOW + e * MIN, latest: l === null ? null : NOW + l * MIN }, NOW).word;
  assert.equal(w(null, null), 'Time not known');
  assert.equal(w(12, 19), '12 to 19 min');
  assert.equal(w(31, null), 'About 31 min');
  assert.equal(w(null, 75), '1 h 15 min');
  assert.equal(w(-3, 6), 'May be ready');
  assert.equal(w(-9, -2), 'Ready');
});

test('one start of the game is one session, with the contracts that ended in it', () => {
  const H = 60 * MIN;
  const s = sessionsOf(
    [stint({ joined_ms: H, left_ms: 2 * H, uptime_s: 3600 }), stint({ joined_ms: 2 * H, left_ms: 3 * H, uptime_s: 3600, dropped: true }), stint({ log_started: 'b', joined_ms: 10 * H, left_ms: 11 * H, uptime_s: 1800 }), stint({ log_started: null, joined_ms: 20 * H, left_ms: null })],
    [run(1.5 * H), run(2.5 * H), run(2.6 * H, 'fail'), run(10.5 * H), run(null)],
    21 * H,
  );
  assert.deepEqual(s.map((x) => [x.from / H, x.to === null ? null : x.to / H, x.play_s, x.contracts, x.drops]), [[20, null, 3600, 0, 0], [10, 11, 1800, 1, 0], [1, 3, 7200, 2, 1]]);
  assert.deepEqual(sessionsOf([stint({})], null, 5).map((x) => x.contracts), [null]);
});

test('a window that hides places names no contract and no step', () => {
  for (const kind of ['steps', 'contracts', 'cooldowns'] as const) {
    const said = spokenLog(view(kind, log, false));
    assert.doesNotMatch(said, /Sample|coolant|haul|Patrol|Courier|depot|Salvage|Bounty/, kind);
    assert.match(said, /\d/);
  }
});

test('no money, no giver and no server reach a panel', () => {
  const secret = { reward: 424242, giver: 'Giver Sample', wallet: 515151 };
  const l = logbookOf({
    missions: { active: [{ ...secret, key: 'k', title: 'A', shared: false, tracked: true, objective: null, objectives_done: null, objectives_total: null, expires_ms: null }], session: { game_start_ms: 1, ...secret } } as never,
    cooldowns: { items: [{ ...secret, title: 'A', earliest_ms: null, latest_ms: null }] } as never,
    stints: null, runs: null, usage: null, settings: { gamelog: true, missions: true, sessions: false },
  });
  assert.doesNotMatch(JSON.stringify(l), /424242|515151|Giver/);
  assert.deepEqual(l.off, { missions: null, sessions: 'Shard history' });
});

test('the list fits its box: larger with room, least important rows out first, and it says how many', () => {
  const v = view('steps') as Extract<LogView, { t: 'list' }>;
  const big = logFit(v, { w: 900, h: 500, px: 16 });
  assert.ok(big.px > 16 && big.rows.length === 3 && big.more === null);
  assert.ok(big.spread > 0 && big.spread <= 1, 'the rest of the height is between the rows');
  const small = logFit(v, { w: 300, h: 60, px: 14 });
  assert.ok(small.px >= 11 && small.rows.length < 3);
  assert.equal(small.rows[0]!.mark, 'now');
  assert.match(small.more!, /^\+\d (done|more)$/);
  for (const kind of LOG_LISTS) {
    const l = view(kind) as Extract<LogView, { t: 'list' }>;
    for (const w of [120, 240, 480, 1200]) for (const h of [40, 90, 200, 600]) {
      const f = logFit(l, { w, h, px: 14 });
      assert.ok(f.rows.length >= 1 && f.cols >= 1 && f.px >= 11, `${kind} ${w}x${h}`);
      assert.equal(f.rows.length + Number(f.more?.match(/\d+/)?.[0] ?? 0), l.rows.length, `${kind} ${w}x${h}`);
    }
  }
});

test('titles and history stay in the windows of the PC', () => {
  const src = (f: string) => readFileSync(new URL(`../src/${f}`, import.meta.url), 'utf8');
  for (const f of ['App.svelte', 'DisplayApp.svelte']) assert.match(src(f), /stores\/logbook\.svelte/, f);
  assert.doesNotMatch(src('RemoteApp.svelte'), /logbook/);
  const p = parsePanel({ format: 'starorg-codex-panel', version: 1, name: 'x', size: { default: [8, 4], min: [4, 2], max: [16, 8] }, elements: [{ kind: 'logbook', at: [0, 0, 24, 24], of: 'steps' }] });
  assert.ok(p.ok, JSON.stringify(p));
  assert.match(JSON.stringify(surfaceReport(p.panel)), /logbook/i);
});

test('a long name takes a second line where the height has one, those that matter most first', () => {
  const row = (name: string, keep: number) => ({ mark: null, name, cells: ['1 of 3'], tone: undefined, keep });
  const v = { t: 'list', title: null, sum: null, head: null, rows: [row('A contract with quite a long name', 2), row('Another one with quite a long name', 1)] } as unknown as Parameters<typeof logFit>[0];
  const lines = (h: number) => logFit(v, { w: 220, h, px: 11 }).rows.map((r) => r.lines);
  assert.deepEqual(lines(40), [1, 1]);
  assert.deepEqual(lines(52), [1, 2]);
  assert.deepEqual(lines(90), [2, 2]);
});
