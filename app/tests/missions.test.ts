// Live telemetry -> Missions (src/lib/missions.ts): cooldown words per decision 15, money,
// the wallet path, the stats view over the two history files, and the TS mock's missions demo
// states. Synthetic rows only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { auec, cooldownLine, dayOf, farmRowState, farmSessionText, missionStats, netPath, objectivesText, quietHidden, readyStage, relText, signed, typicalText, waitText, windowBar, HEALTH_VIEW, PAYOUT_RULE, QUIET_TEXT, RESULT_VIEW, STAGE_VIEW } from '../src/lib/missions.ts';
import { sectionPlan } from '../src/lib/telemetry.ts';
import { createTelemetryMock, demoRuns, MISSIONS_DEMO_STATES, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { FarmRow, MissionCooldowns, MissionRun, MissionsView, TelemetryEvent, TelemetryStint } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const NOW = Date.UTC(2026, 10, 20, 12, 0, 0);
const MIN = 60_000;

test('waits and relative times', () => {
  assert.equal(waitText(45_000), '45 s');
  assert.equal(waitText(61_000), '2 min');
  assert.equal(waitText(65 * MIN), '1 h 05 min');
  assert.equal(relText(NOW + 12 * MIN, NOW), 'in 12 min');
  assert.equal(relText(NOW - 3 * MIN, NOW), '3 min ago');
});

test('a cooldown: the latest time is firm, the earliest only an estimate, never "available"', () => {
  const gd = { basis: 'gamedata' as const, earliest_ms: NOW + 10 * MIN, latest_ms: NOW + 20 * MIN };
  const before = cooldownLine(gd, NOW);
  assert.equal(before.text, 'Maybe in 10 min (estimate), back in 20 min at the latest');
  assert.equal(before.back, false);
  assert.equal(before.basis, 'game data');
  const between = cooldownLine(gd, NOW + 15 * MIN);
  assert.equal(between.text, 'Maybe back now (estimate), back in 5 min at the latest');
  assert.equal(between.back, false, 'past the estimate is not "back"');
  const after = cooldownLine(gd, NOW + 20 * MIN);
  assert.deepEqual([after.text, after.back, after.tone], ['Back on the board', true, 'success']);
  // Observed: no firm bound, so never "back".
  const obs = cooldownLine({ basis: 'observed', earliest_ms: NOW - MIN, latest_ms: null }, NOW);
  assert.deepEqual([obs.text, obs.back], ['Maybe back now (estimate)', false]);
  assert.equal(cooldownLine({ basis: 'none', earliest_ms: null, latest_ms: null }, NOW).text, 'No timer known');
});

test('money, objectives and labels', () => {
  assert.equal(auec(12500), '12,500 aUEC');
  assert.equal(auec(12500, true), '+12,500 aUEC');
  assert.equal(auec(-1200, true), '−1,200 aUEC');
  assert.equal(auec(0, true), '0 aUEC');
  assert.equal(auec(null), '—');
  assert.equal(objectivesText(1, 3), '1/3 objectives');
  assert.equal(objectivesText(1, 1), '1/1 objective');
  assert.equal(objectivesText(null, 3), null);
  for (const r of ['complete', 'fail', 'abandon', 'withdrawn', 'expired'] as const) assert.ok(RESULT_VIEW[r].label);
  for (const l of ['ok', 'degraded', 'bad', 'unknown'] as const) assert.ok(HEALTH_VIEW[l].hint);
});

test('the net path spans the box and needs two points', () => {
  assert.equal(netPath([], 100, 10), null);
  assert.equal(netPath([[0, 5]], 100, 10), null);
  const p = netPath(
    [
      [0, 0],
      [50, 100],
      [100, -100],
    ],
    100,
    10,
  )!;
  assert.equal(p, 'M0.0,5.0 L50.0,0.0 L100.0,10.0');
});

const stint = (joined: number, mins: number, over: Partial<TelemetryStint> = {}): TelemetryStint => ({
  channel: 'LIVE',
  build: null,
  shard: 'pub_euw1b_1_010',
  shard_short: 'euw1b 010',
  region_code: 'euw1',
  region: 'Europe West',
  log_started: null,
  joined_ms: joined,
  left_ms: joined + mins * MIN,
  left_reason: 'leave',
  uptime_s: mins * 60,
  systems: [],
  disconnects: 0,
  dropped: false,
  ...over,
});

const run = (ended: number, contract: string | null, result: MissionRun['result'], over: Partial<MissionRun> = {}): MissionRun => ({
  key: `k${ended}`,
  contract,
  title: contract ? `${contract} title` : null,
  mission_type: 'Bounty',
  accepted_ms: ended - 10 * MIN,
  ended_ms: ended,
  dur_s: 600,
  result,
  shared: false,
  ...over,
});

test('stats from the two history files: totals, ends, regions, days and contracts', () => {
  const tz = 'UTC';
  const stints = [
    stint(NOW - 2 * 3600_000, 90, { left_reason: 'dropped', dropped: true, disconnects: 1 }),
    stint(NOW - 26 * 3600_000, 30, { shard: 'pub_use1b_1_020', region: 'US East', region_code: 'use1' }),
    stint(NOW - 30 * 86_400_000, 120),
  ];
  const runs = [
    run(NOW - 3600_000, 'Test_Bounty_Easy', 'complete', { dur_s: 300 }),
    run(NOW - 2 * 3600_000, 'Test_Bounty_Easy', 'complete', { dur_s: 900 }),
    run(NOW - 3 * 3600_000, 'Test_Bounty_Easy', 'fail'),
    run(NOW - 4 * 3600_000, 'Test_Delivery', 'abandon'),
    run(NOW - 5 * 3600_000, 'Test_Shared', 'complete', { shared: true }),
  ];
  const s = missionStats(stints, runs, NOW, 14, tz);
  assert.equal(s.totals.pu_s, 240 * 60);
  assert.equal(s.totals.stints, 3);
  assert.equal(s.totals.shards, 2);
  assert.equal(s.totals.dropped, 1);
  assert.equal(s.totals.drops_per_10h, 2.5);
  assert.equal(s.totals.longest_stint_s, 7200);
  assert.equal(s.totals.median_stint_s, 5400);
  assert.deepEqual([s.totals.runs, s.totals.complete, s.totals.shared], [5, 3, 1]);
  assert.equal(s.totals.first_ms, NOW - 30 * 86_400_000);
  assert.deepEqual(s.ends, [
    { reason: 'leave', n: 2 },
    { reason: 'dropped', n: 1 },
  ]);
  assert.deepEqual(
    s.regions.map((r) => [r.region, r.time_s, r.stints, r.disconnects]),
    [
      ['Europe West', 210 * 60, 2, 1],
      ['US East', 30 * 60, 1, 0],
    ],
  );
  // The 30-day-old stint is out of the 14 days; local (here UTC) days, newest first.
  assert.deepEqual(
    s.days.map((d) => [d.day, d.play_s, d.runs, d.complete]),
    [
      [dayOf(NOW, tz), 90 * 60, 5, 3],
      [dayOf(NOW - 86_400_000, tz), 30 * 60, 0, 0],
    ],
  );
  // Shared runs are not your contracts; the median is of the completed runs.
  assert.deepEqual(
    s.contracts.map((c) => [c.contract, c.runs, c.complete, c.fail, c.abandon, c.median_dur_s]),
    [
      ['Test_Bounty_Easy', 3, 2, 1, 0, 600],
      ['Test_Delivery', 1, 0, 0, 1, null],
    ],
  );
  // Nothing at all: zeros, no crash.
  const empty = missionStats(null, undefined, NOW);
  assert.deepEqual([empty.totals.runs, empty.totals.stints, empty.totals.first_ms, empty.days.length], [0, 0, null, 0]);
});

test('the missions section is a card only with Game.log events and Missions on', () => {
  const off = { alertsOn: false, alertCount: 0, connected: false, replay: false, hasFrame: false, historySamples: 0, gamelogOn: false, missionsOn: false, recordOn: false, recordingCount: 0, recordingNow: false, recordError: false };
  const row = sectionPlan(off).rows.find((r) => r.id === 'missions')!;
  assert.equal(row.settings, true);
  assert.ok(sectionPlan({ ...off, gamelogOn: true, missionsOn: true }).cards.includes('missions'));
});

const ptu = { install: 'inst-7f3a', channel: 'PTU' };
const settings = (missions: boolean) => ({ enabled: true, port: 50051, triggers: false, record: false, gamelog: true, people: false, sessions: false, missions });

async function demo(extra: Partial<TelemetryMockData>) {
  const frameEv = samples.telemetry_event_frame as TelemetryEvent;
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: frameEv, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, missions: samples.telemetry_missions_joined, missionCooldowns: samples.telemetry_mission_cooldowns, ...extra };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw new Error(`${c}: ${msg}`);
    },
    log: () => {},
    every: () => () => {},
  });
  const h = m.handlers;
  await h.telemetry_configure({ req: { target: ptu, settings: settings(true), replace_other: false } });
  await h.telemetry_start({ req: ptu });
  return h;
}

test('the browser mock moves the missions to now and shows each demo state', async () => {
  const before = Date.now();
  const h = await demo({ missionsNow: true });
  const v = (await h.telemetry_missions({})) as MissionsView;
  const latest = Math.max(...v.active.map((a) => a.accepted_ms ?? 0), ...v.recent.map((r) => r.ended_ms ?? 0), ...v.summary.timeline.map((e) => e.t_ms ?? 0));
  assert.ok(latest >= before - 61_000 && latest <= Date.now(), 'the latest time a minute ago');
  const c = await h.telemetry_mission_cooldowns({});
  assert.ok(c && c.items.every((x) => x.last_end_ms > before - 3600_000), 'cooldowns moved too');
  assert.equal(v.history_rev, (await h.telemetry_mission_history({})).revision);

  assert.deepEqual(MISSIONS_DEMO_STATES, ['empty', 'busy', 'bad', 'quiet', 'arena']);
  const empty = (await (await demo({ missionsDemo: 'empty' })).telemetry_missions({})) as MissionsView;
  assert.deepEqual([empty.active.length, empty.recent.length, empty.wallet.net], [0, 0, null]);
  const bad = (await (await demo({ missionsDemo: 'bad' })).telemetry_missions({})) as MissionsView;
  assert.equal(bad.health.level, 'bad');
  assert.ok(bad.health.reasons.length > 0 && bad.health.reasons.length <= 3);
  const busy = await demo({ missionsDemo: 'busy' });
  const hist = await busy.telemetry_mission_history({});
  assert.ok(hist.items.length >= 40);
  const s = missionStats([], hist.items, Date.now());
  assert.ok(s.contracts.length >= 3 && s.days.length >= 10);
  // Synthetic only: no mission id, no handle.
  const all = JSON.stringify([v, empty, bad, hist, demoRuns(NOW)]);
  assert.ok(!all.includes('TestPilot') && !all.includes('-4000-8000-'));
});

test('review fixes: signs, health words, payout estimate, a config timer without a latest', () => {
  assert.equal(signed(50), '+50');
  assert.equal(signed(-50), '-50');
  assert.equal(signed(0), '0');
  // Claims no more than the fold knows.
  assert.equal(HEALTH_VIEW.ok.hint, 'Nothing bad logged');
  assert.equal(HEALTH_VIEW.unknown.label, 'Not on a PU server');
  assert.match(PAYOUT_RULE, /estimates/);
  assert.match(PAYOUT_RULE, /2 minutes/);
  // `cooldown_min` only (no latest): an estimate, never "back on the board".
  const NOW = Date.UTC(2026, 0, 1, 10);
  const c = { basis: 'config' as const, earliest_ms: NOW - 60_000, latest_ms: null };
  const l = cooldownLine(c, NOW + 3 * 3600_000);
  assert.equal(l.back, false);
  assert.match(l.text, /estimate/);
  assert.doesNotMatch(l.text, /at the latest|Back on the board/);
});

test('the mock history keeps no toast title, the live view does', async () => {
  const h = await demo({ missionsNow: true });
  const v = (await h.telemetry_missions({})) as MissionsView;
  assert.ok(v.recent.some((r) => r.title !== null), 'in memory: the toast title');
  const hist = await h.telemetry_mission_history({});
  assert.ok(hist.items.length > 0 && hist.items.every((r) => r.title === null), 'never in the history');
});

// ---- package B: farm, stages, quiet ------------------------------------------------------

test('readyStage has the Rust ready_stage vectors', () => {
  // The same vectors as cooldowns/tests.rs `ready_stage_goes_maybe_at_the_earliest_and_up_at_the_latest`.
  const B = Date.UTC(2026, 0, 1, 10);
  const MIN = 60_000;
  const [e, l] = [B + 12 * MIN, B + 18 * MIN];
  assert.equal(readyStage(e, l, e - 1), null, 'before');
  assert.equal(readyStage(e, l, e), 'maybe', 'at earliest');
  assert.equal(readyStage(e, l, l - 1), 'maybe');
  assert.equal(readyStage(e, l, l), 'up', 'at latest');
  assert.equal(readyStage(e, null, l + 3_600_000), 'maybe', 'no latest: never up');
  assert.equal(readyStage(null, l, l), null, 'no earliest: no stage');
  assert.equal(readyStage(null, null, l), null);
  // Never "available" from the earliest time alone.
  assert.doesNotMatch(STAGE_VIEW.maybe.label + STAGE_VIEW.maybe.hint, /available/i);
  assert.equal(STAGE_VIEW.maybe.label, 'May be up');
  assert.equal(cooldownLine({ basis: 'gamedata', earliest_ms: e, latest_ms: l }, e + 1).stage, 'maybe');
  assert.equal(cooldownLine({ basis: 'gamedata', earliest_ms: e, latest_ms: l }, l).stage, 'up');
});

test('the window bar runs from the last end to the latest time with a tick at the earliest', () => {
  const end = Date.UTC(2026, 0, 1, 14, 0);
  const MIN = 60_000;
  const b = windowBar(end, end + 5 * MIN, end + 20 * MIN, end + 10 * MIN, 'UTC')!;
  assert.equal(b.tick, 0.25);
  assert.equal(b.now, 0.5);
  assert.equal(b.text, 'back between 14:05 and 14:20');
  // Clamped, and without a latest time the bar ends at the earliest (no tick).
  const n = windowBar(end, end + 5 * MIN, null, end + 60 * MIN, 'UTC')!;
  assert.deepEqual([n.now, n.tick], [1, null]);
  assert.match(n.text, /about 14:05 \(an estimate\)/);
  assert.equal(windowBar(end, null, null, end, 'UTC'), null, 'nothing to draw');
  assert.equal(windowBar(end, end, null, end, 'UTC'), null, 'no span');
});

test('the farm session says when its total includes estimates or is partial', () => {
  const start = Date.UTC(2026, 0, 1, 13, 30);
  const t = farmSessionText({ start_ms: start, runs: 3, earned: 37_500, partial: false, estimated: true, rate_h: 62_000 }, 'UTC');
  assert.equal(t.runs, '3 runs since 13:30');
  assert.equal(t.earned, 'Earned about 37,500 aUEC (includes estimates)');
  assert.equal(t.rate, 'about 62,000 aUEC per hour');
  assert.equal(t.notes.length, 1);
  assert.match(t.notes[0]!, /typical payout/);
  const p = farmSessionText({ start_ms: start, runs: 1, earned: null, partial: true, estimated: false, rate_h: null }, 'UTC');
  assert.deepEqual([p.runs, p.earned, p.rate], ['1 run since 13:30', 'Earned: not known yet', null]);
  assert.match(p.notes[0]!, /^Partial/);
  assert.equal(typicalText({ typical_auec: 12_500, typical_samples: 2 }), 'typical 12,500 aUEC, from 2 payouts seen this session');
  assert.equal(typicalText({ typical_auec: null, typical_samples: 0 }), null);
});

test('a farm row is running, or cooling with a stage and a window', () => {
  const end = Date.UTC(2026, 0, 1, 14, 0);
  const MIN = 60_000;
  const row: FarmRow = { key: 'k', contract: 'C', title: 'T', runs: 2, typical_auec: null, typical_samples: 0, running_since_ms: null, last_end_ms: end, earliest_ms: end + 5 * MIN, latest_ms: end + 20 * MIN, last_runs: [] };
  const cooling = farmRowState(row, end + MIN, 'UTC');
  assert.deepEqual([cooling.running, cooling.stage], [false, null]);
  assert.match(cooling.text, /maybe in 4 min \(estimate\)/);
  assert.equal(farmRowState(row, end + 6 * MIN, 'UTC').stage, 'maybe');
  assert.equal(farmRowState(row, end + 20 * MIN, 'UTC').text, 'Back on the board');
  const running = farmRowState({ ...row, running_since_ms: end + 30 * MIN }, end + 31 * MIN, 'UTC');
  assert.deepEqual([running.running, running.stage, running.bar, running.text], [true, null, null, 'Running since 14:30']);
});

test('quiet hides the farm and timers until Show them, for this visit only', () => {
  assert.equal(quietHidden({ quiet: false }, null, 5), false);
  assert.equal(quietHidden(null, null, 5), false);
  assert.equal(quietHidden({ quiet: true }, null, 5), true);
  assert.equal(quietHidden({ quiet: true }, 5, 5), false, 'shown on this visit');
  assert.equal(quietHidden({ quiet: true }, 5, 9), true, 'a new visit hides again');
  assert.match(QUIET_TEXT, /Earlier timers are hidden/);
});

test('the mock serves the samples farm moved to now, and a quiet state', async () => {
  const before = Date.now();
  const h = await demo({ missionsNow: true });
  const c = (await h.telemetry_mission_cooldowns({})) as MissionCooldowns;
  const names = c.farm.rows.map((r) => [r.contract, r.runs, r.running_since_ms !== null]);
  assert.deepEqual(names, [['Mock_Courier_Run', 3, true], ['Mock_Delivery_Easy', 2, false]]);
  assert.ok(c.farm.session && c.farm.session.estimated && c.farm.session.rate_h !== null);
  assert.ok(c.farm.session.start_ms > before - 2 * 3600_000, 'moved to now');
  assert.ok(c.farm.rows.every((r) => r.last_runs.every((x) => x.ended_ms > before - 2 * 3600_000)));
  assert.equal(c.farm.quiet, false);
  const quiet = await demo({ missionsDemo: 'quiet' });
  const q = (await quiet.telemetry_mission_cooldowns({})) as MissionCooldowns;
  assert.equal(q.farm.quiet, true);
  assert.equal(((await quiet.telemetry_missions({})) as MissionsView).session.visit_touched, 0);
  // A Clear of the history empties the farm too.
  await h.telemetry_mission_history_clear({});
  const cleared = (await h.telemetry_mission_cooldowns({})) as MissionCooldowns;
  assert.deepEqual([cleared.farm.rows.length, cleared.farm.session], [0, null]);
});
