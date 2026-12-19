// Live telemetry -> Missions (src/lib/missions.ts): cooldown words per decision 15, money,
// the wallet path, the stats view over the two history files, and the TS mock's missions demo
// states. Synthetic rows only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { auec, cooldownLine, dayOf, missionStats, netPath, objectivesText, relText, signed, waitText, HEALTH_VIEW, PAYOUT_RULE, RESULT_VIEW } from '../src/lib/missions.ts';
import { sectionPlan } from '../src/lib/telemetry.ts';
import { createTelemetryMock, demoRuns, MISSIONS_DEMO_STATES, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { MissionRun, MissionsView, TelemetryEvent, TelemetryStint } from '../src/lib/contract/telemetry.ts';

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
  const latest = Math.max(...v.active.map((a) => a.accepted_ms ?? 0), ...v.recent.map((r) => r.ended_ms ?? 0));
  assert.ok(latest >= before - 61_000 && latest <= Date.now(), 'the latest time a minute ago');
  const c = await h.telemetry_mission_cooldowns({});
  assert.ok(c && c.items.every((x) => x.last_end_ms > before - 3600_000), 'cooldowns moved too');
  assert.equal(v.history_rev, (await h.telemetry_mission_history({})).revision);

  assert.deepEqual(MISSIONS_DEMO_STATES, ['empty', 'busy', 'bad']);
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
