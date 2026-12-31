import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import type { MissionRun, TelemetryStint } from '../src/lib/contract/telemetry.ts';
import { Poller } from '../src/lib/designer/poller.ts';
import { LOG_FAILED, NO_ANSWERS, NO_READER, cooldownWord, holdOrEmpty, liveReader, logFit, logTime, logView, logbookOf, sampleLog, sessionsOf, spokenLog as spoken, stepText, type LogApi, type LogView, type Logbook } from '../src/lib/designer/logbookPart.ts';
import { LOG_LISTS, parsePanel } from '../src/lib/designer/panel.ts';
import { surfaceReport } from '../src/lib/designer/surfaces.ts';

const NOW = Date.UTC(2026, 11, 30, 18, 0);
const MIN = 60_000;
const log = sampleLog(NOW);
const view = (of: Parameters<typeof logView>[0], l: Logbook | null = log, names = true) => logView(of, l, NOW, names, 'UTC');
const spokenLog = (v: LogView) => {
  const s = v.t === 'list' ? spoken(v) : { title: v.text, rows: [] };
  return [s.title, ...s.rows].join('; ');
};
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
  const w = (current: string | null, steps = c.steps) => rows(view('steps', { ...log, contracts: [{ ...c, current, objective: current, steps }] }));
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
  assert.equal(text(view('steps', none({ contracts: [{ ...log.contracts![0]!, objective: null, current: null, steps: [] }] }))), 'This contract lists no steps');
  assert.equal(text(view('cooldowns', none({ cooldowns: [] }))), 'No cooldown running');
  assert.equal(text(view('sessions', none({ stints: [] }))), 'No earlier session kept yet');
  assert.equal(text(view('totals', none({ stints: [], runs: [], usage: null }))), 'Nothing counted yet');
  assert.match(text(view('contracts', none({ off: { missions: 'Missions', sessions: null } }))), /^Turn on "Missions" in Settings/);
  // A contract without steps or a limit: a dash, not "0 of 0".
  assert.deepEqual(rows(view('contracts')).map((r) => r.cells), [['19:41', '1 of 3'], [null, '1 done'], [null, null]]);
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
    ...NO_ANSWERS,
    missions: { backfill_pending: 0, tracked_contract: { objective: null, objectives_total: null }, active: [{ ...secret, key: 'k', title: 'A', shared: false, tracked: true, objective: null, objectives_done: null, objectives_total: null, expires_ms: null }], session: { ...secret } } as never,
    cooldowns: { items: [{ ...secret, title: 'A', earliest_ms: null, latest_ms: null }] } as never,
    settings: { gamelog: true, missions: true, sessions: false },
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

const H = 60 * MIN;
const kept = (o: Partial<Parameters<typeof logbookOf>[0]>) => logbookOf({ ...NO_ANSWERS, settings: { gamelog: true, missions: true, sessions: true }, ...o });
const sessions = (items: TelemetryStint[], backfill_pending = 0) => ({ items, backfill_pending, error: null });
const history = (items: MissionRun[], o: { cleared_ms?: number; error?: string } = {}) => ({ items, cleared_ms: o.cleared_ms ?? null, error: o.error ?? null });
const missions = (o: object = {}) => ({ active: [], backfill_pending: 0, tracked_contract: { objective: null, objectives_total: null }, ...o }) as never;
/** Three starts of the game, two hours each, 30, 20 and 10 hours ago. */
const three = ['a', 'b', 'c'].map((log_started, i) => stint({ log_started, joined_ms: NOW - (30 - 10 * i) * H, left_ms: NOW - (28 - 10 * i) * H, uptime_s: 7200 }));
const contractsIn = (l: Logbook) => {
  const v = view('sessions', l);
  return v.t === 'list' && v.head!.includes('Contracts') ? rows(v).map((r) => r.cells[1]) : null;
};

test('contracts of a session that were never counted are a dash, not 0', () => {
  const ran = (...ago: number[]) => ago.map((h) => run(NOW - h * H));
  assert.deepEqual(contractsIn(kept({ missions: missions(), sessions: sessions(three), history: history(ran(19, 25)) })), ['0', '1', null], 'before the oldest contract kept');
  assert.deepEqual(contractsIn(kept({ missions: missions(), sessions: sessions(three), history: history(ran(9), { cleared_ms: NOW - 15 * H }) })), null, 'the session the first one ended in began before it: none is known whole');
  assert.deepEqual(contractsIn(kept({ missions: missions(), sessions: sessions(three), history: history(ran(9, 25), { cleared_ms: NOW - 15 * H }) })), ['1', null, null], 'before the last Clear');
  for (const o of [{ history: history([]) }, { history: history(ran(9, 25), { error: 'x' }) }, { history: null }, { missions: missions({ backfill_pending: 2 }), history: history(ran(9, 25)) }]) assert.equal(contractsIn(kept({ missions: missions(), sessions: sessions(three), ...o })), null);
  // Missions off: nothing after the newest contract kept was counted.
  assert.deepEqual(contractsIn(kept({ sessions: sessions(three), history: history(ran(17.99, 31)), settings: { gamelog: true, missions: false, sessions: true } })), [null, '1', '0']);
  const reading = view('sessions', kept({ missions: missions({ backfill_pending: 2 }), sessions: sessions(three), history: history(ran(9)) }));
  assert.match(reading.t === 'list' ? reading.title! : '', /still being read/);
  const names = (l: Logbook) => rows(view('totals', l)).map((r) => r.name).join();
  assert.doesNotMatch(names(kept({ missions: missions(), sessions: sessions(three), history: history([]) })), /Contracts/);
  assert.match(names(kept({ missions: missions(), sessions: sessions(three), history: history(ran(9)) })), /Contracts/);
});

test('a contract that ended in no session kept is credited to none', () => {
  const at = (...ago: number[]) => sessionsOf(three, ago.map((h) => run(NOW - h * H)), NOW).map((s) => s.contracts);
  assert.deepEqual(at(9, 15, 24), [1, 0, 0], 'hours after the last leave');
  assert.deepEqual(at(18 - 0.5 / 60), [0, 1, 0], 'half a minute after the leave');
});

test('the start of the game that runs is no earlier session, with or without Missions', () => {
  const game = { session: { channel: 'LIVE', log_started: 'c' } };
  assert.equal(rows(view('sessions', kept({ sessions: sessions(three), game }))).length, 2);
  assert.equal(rows(view('sessions', kept({ sessions: sessions(three), game: { session: { channel: 'PTU', log_started: 'c' } } }))).length, 3);
  assert.equal(rows(view('sessions', kept({ sessions: sessions(three) }))).length, 3);
});

test('"of N" only by the total of the live link, and never against the steps listed', () => {
  const step = (text: string, state: 'done' | 'named' | 'now') => ({ text, kind: null, state });
  const a = (o: object) => ({ key: 'k', title: 'A', shared: false, tracked: true, objective: null, objectives_done: 1, objectives_total: 3, expires_ms: null, ...o });
  const of = (row: object, link: object = {}) => kept({ missions: missions({ active: [a(row)], tracked_contract: { objective: null, objectives_total: null, ...link } }) });
  const sum = (l: Logbook) => { const v = view('steps', l); return v.t === 'list' ? v.sum : v.text; };
  const steps = [step('One', 'done'), step('Two', 'named')];
  assert.equal(sum(of({ steps }, { objectives_total: 3 })), '1 of 3 done');
  assert.equal(sum(of({ steps })), '1 done so far', 'the log counts what it named');
  assert.deepEqual(rows(view('contracts', of({ steps, tracked: false }, { objectives_total: 3 })))[0]!.cells, ['1 done'], 'the total is the followed contract\'s');
  assert.equal(sum(of({ steps: [step('One', 'done'), step('Two', 'done')] }, { objectives_total: 3 })), '2 done so far', 'the list says more are done');
  assert.equal(sum(of({ steps: [...steps, step('Three', 'named'), step('Four', 'named')] }, { objectives_total: 3 })), '1 done so far', 'more steps than the total');
  assert.equal(sum(of({ steps: [step('One', 'named')] })), null);
});

test('"Now" is the objective of the live link, on a step not done yet', () => {
  const step = (text: string, state: 'done' | 'named' | 'now') => ({ text, kind: null, state });
  const c = { ...log.contracts![0]!, steps: [step('Go to the depot', 'done'), step('Load', 'now'), step('Go to the depot', 'named')] };
  const said = (o: object) => rows(view('steps', { ...log, contracts: [{ ...c, ...o }] })).map((r) => r.cells[0]);
  assert.deepEqual(said({ current: 'Go to the depot' }), ['Done', 'In progress', 'Now']);
  assert.deepEqual(said({ current: null, objective: 'Go to the depot' }), ['Done', 'In progress', 'Open']);
  assert.deepEqual(said({ current: null, objective: 'Wait' }), ['Done', 'In progress', 'Open', 'Open']);
  const l = kept({ missions: missions({ active: [{ key: 'k', title: 'A', shared: false, tracked: true, objective: 'Load', objectives_done: null, objectives_total: null, expires_ms: null }] }) });
  assert.equal(l.contracts![0]!.current, null, 'the log\'s objective is not the link\'s');
});

test('totals: a counter that began on another day has its own date', () => {
  const usage = (since_ms: number) => ({ usage: { since_ms, launches: 3, menu_s: 60, arena_s: 0, arena_matches: 0, ships: [] }, error: null });
  const v = view('totals', kept({ missions: missions(), sessions: sessions(three), history: history([run(NOW - 9 * H)]), usage: usage(Date.UTC(2025, 11, 31, 23, 30)) }));
  assert.equal(v.t === 'list' && v.title, 'Since 29 Dec 2026');
  assert.deepEqual(rows(v).map((r) => r.name), ['Played', 'Drops', 'Servers joined', 'Contracts done, since 30 Dec 2026', 'Game starts, since 31 Dec 2025', 'In the menu, since 31 Dec 2025', 'Arena, since 31 Dec 2025']);
  const same = rows(view('totals', kept({ sessions: sessions(three), usage: usage(three[0]!.joined_ms) }))).map((r) => r.name);
  assert.ok(!same.some((n) => n.includes('since')), same.join());
  // The year in the same time zone as the day.
  const far = logView('totals', kept({ sessions: sessions([]), usage: usage(Date.UTC(2025, 11, 31, 23, 30)) }), NOW, true, 'Asia/Tokyo');
  assert.equal(far.t === 'list' && far.title, 'Since 1 Jan 2026');
});

test('the next cooldown is the soonest, and says whether that is an estimate', () => {
  const title = (...c: [number | null, number | null][]) => {
    const v = view('cooldowns', { ...log, cooldowns: c.map(([e, l]) => ({ title: 'x', earliest: e === null ? null : NOW + e * MIN, latest: l === null ? null : NOW + l * MIN })) });
    return v.t === 'list' ? v.title : v.text;
  };
  assert.equal(title([30, 40], [5, null]), 'Next ready in about 5 min');
  assert.equal(title([-3, 4], [5, null]), 'Next ready within 4:00');
  assert.equal(title([12, 19]), 'Next ready in about 12 min');
  assert.equal(title([20, 20]), 'Next ready within 20:00');
  assert.equal(title([-9, -2], [null, null]), null);
});

test('a read that failed does not say that Game.log is off', () => {
  const l = kept({ failed: true });
  for (const kind of LOG_LISTS) assert.deepEqual(view(kind, l), { t: 'words', text: LOG_FAILED }, kind);
  assert.notEqual(LOG_FAILED, NO_READER);
  assert.equal((view('steps', kept({})) as { text: string }).text, NO_READER);
});

test('the last holder gone empties what was read', () => {
  const p = new Poller<number>({ read: async () => 1, everyMs: 10, setTimer: () => 0, clearTimer: () => {}, hidden: () => false, onVisible: () => () => {} }, () => {}, () => {});
  let emptied = 0;
  const a = holdOrEmpty(p, () => emptied++);
  const b = holdOrEmpty(p, () => emptied++);
  a();
  a();
  assert.equal(emptied, 0);
  b();
  assert.deepEqual([emptied, p.holders], [1, 0]);
});

test('the cooldowns are read when a contract changed or after a while, the histories go by the minute', async () => {
  let t = 1000;
  let version = 1;
  let asked = 0;
  const r = liveReader({ missions: async () => (version ? { version, history_rev: 0 } : null), missionCooldowns: async () => (asked++, { items: [] }) } as unknown as LogApi, () => t);
  const step = async (ms: number) => ((t += ms), await r.read());
  await step(0);
  await step(2000);
  assert.equal(asked, 1);
  version = 2;
  await step(2000);
  assert.equal(asked, 2);
  await step(15_000);
  assert.equal(asked, 3);
  r.reset();
  assert.ok((await step(1)).cooldowns);
  assert.equal(asked, 4);
  version = 0;
  assert.equal((await step(1)).cooldowns, null);
  assert.equal(logTime('sessions', NOW + 59_999), NOW);
  assert.equal(logTime('steps', NOW + 5), NOW + 5);
});

test('a screen reader gets one entry a row', () => {
  const s = spoken(view('steps') as Extract<LogView, { t: 'list' }>);
  assert.deepEqual([s.title, s.rows.length], ['Relay repair at Sample Station, 1 of 3 done', 3]);
  assert.match(readFileSync(new URL('../src/components/designer/elements/LogbookElement.svelte', import.meta.url), 'utf8'), /<ul>\{#each spoken\.rows/);
});
