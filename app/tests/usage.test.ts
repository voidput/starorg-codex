// Live telemetry -> Stats and the away view (src/lib/usage.ts, package D): connections from
// stints, the servers, ships and seats tables, the play time card, awayView for each kind and
// for the PU, the away block's "unknown" texts, the arena chip and the TS mock's totals.
// Synthetic rows only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { arenaChip, awayBlock, awayShown, awayView, classText, CLOSED_LOG_AGE_MS, connections, historyCounts, historyReadKey, playtime, seatRows, serverRows, shipRows, UNKNOWN } from '../src/lib/usage.ts';
import { createTelemetryMock, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import { statusHero, type PagePhase } from '../src/lib/telemetry.ts';
import type { CvarState, GameLogView, ShipUse, TelemetryContext, TelemetryEvent, TelemetryStint, TelemetryUsage, TelemetryUsageTotals } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const NOW = Date.UTC(2026, 10, 20, 12, 0, 0);
const MIN = 60_000;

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

const ship = (cls: string, role: string, seat: string | null, mins: number, flights = 0): ShipUse => ({ class: cls, role, seat, seconds: mins * 60, flights });

const totals = (over: Partial<TelemetryUsageTotals> = {}): TelemetryUsageTotals => ({ since_ms: NOW - 30 * 86_400_000, launches: 4, menu_s: 600, arena_s: 1200, arena_matches: 2, ships: [], ...over });

test('connections: a shard change keeps the connection, a leave or another game start does not', () => {
  const A = 'Log A';
  const B = 'Log B';
  const st = [
    stint(NOW - 300 * MIN, 30, { log_started: A, left_reason: 'shard_change' }),
    stint(NOW - 270 * MIN, 30, { log_started: A, left_reason: 'leave' }), // after a shard change: same connection
    stint(NOW - 200 * MIN, 30, { log_started: A, left_reason: 'dropped', dropped: true }), // after a leave: new
    stint(NOW - 160 * MIN, 30, { log_started: A }), // after a drop: new
    stint(NOW - 100 * MIN, 30, { log_started: B }), // another game start: new
    stint(NOW - 50 * MIN, 30), // no game start: its own
  ];
  assert.equal(connections(st), 5);
  // The order given does not matter (the list comes newest first).
  assert.equal(connections([...st].reverse()), 5);
  assert.equal(connections(null), 0);
});

test('servers: grouped by short name, most time first, with visits and drops, at most six', () => {
  const st = [
    stint(NOW - 10 * MIN, 30, { shard_short: 'euw1b 010' }),
    stint(NOW - 20 * MIN, 60, { shard_short: 'use1b 020', dropped: true }),
    stint(NOW - 30 * MIN, 20, { shard_short: 'euw1b 010' }),
    stint(NOW - 40 * MIN, 5, { shard_short: null, shard: 'pub_apse2a_1_003' }),
    ...Array.from({ length: 6 }, (_, i) => stint(NOW - (50 + i) * MIN, 1, { shard_short: `x ${i}` })),
  ];
  const rows = serverRows(st);
  assert.equal(rows.length, 6);
  assert.deepEqual(rows.slice(0, 3), [
    { server: 'use1b 020', time_s: 3600, visits: 1, dropped: 1 },
    { server: 'euw1b 010', time_s: 3000, visits: 2, dropped: 0 },
    { server: 'pub_apse2a_1_003', time_s: 300, visits: 1, dropped: 0 },
  ]);
  // Equal time: more visits, then the name.
  assert.deepEqual(
    rows.slice(3).map((r) => r.server),
    ['x 0', 'x 1', 'x 2'],
  );
});

test('ships: grouped by class over every seat, flights summed, most time first; seats over every ship', () => {
  const ships = [
    ship('MOCK_Hauler', 'pilot', 'Pilot', 180, 2),
    ship('MOCK_Fighter', 'pilot', 'Pilot', 370, 9),
    ship('MOCK_Hauler', 'crew', 'Copilot', 40),
    ship('MOCK_Gunship', 'gunner', 'Turret Top', 25),
    ship('MOCK_Gunship', 'gunner', null, 5),
    ship('MOCK_Racer', 'pilot', null, 0, 1),
  ];
  assert.deepEqual(
    shipRows(ships).map((r) => [r.name, r.seconds, r.flights]),
    [
      ['MOCK Fighter', 370 * 60, 9],
      ['MOCK Hauler', 220 * 60, 2],
      ['MOCK Gunship', 30 * 60, 0],
      ['MOCK Racer', 0, 1],
    ],
  );
  assert.equal(shipRows(ships, 2).length, 2);
  // Seat label, else the role in words; a flight-only row has no seat time.
  assert.deepEqual(
    seatRows(ships).map((r) => [r.seat, r.seconds, r.ships]),
    [
      ['Pilot', 550 * 60, 2],
      ['Copilot', 40 * 60, 1],
      ['Turret Top', 25 * 60, 1],
      ['Gunner', 5 * 60, 1],
    ],
  );
  assert.equal(classText('MOCK_Fighter_000000001234'), 'MOCK Fighter');
  assert.deepEqual(shipRows(null), []);
  assert.deepEqual(seatRows(undefined), []);
});

test('play time: PU time from the stints, the rest from the totals; null before anything was counted', () => {
  const st = [stint(NOW - 100 * MIN, 30, { log_started: 'A', left_reason: 'shard_change' }), stint(NOW - 60 * MIN, 50, { log_started: 'A', shard: 'pub_use1b_1_020', shard_short: 'use1b 020' })];
  const p = playtime(st, totals(), NOW);
  assert.deepEqual([p.pu_s, p.arena_s, p.menu_s, p.launches, p.arena_matches, p.connections, p.shards], [80 * 60, 1200, 600, 4, 2, 1, 2]);
  assert.equal(p.typical_stay_s, 40 * 60);
  assert.equal(p.usage_since_ms, NOW - 30 * 86_400_000);
  assert.equal(p.servers.length, 2);
  const none = playtime(st, totals({ since_ms: null }), NOW);
  assert.deepEqual([none.arena_s, none.menu_s, none.launches, none.arena_matches], [null, null, null, null]);
  assert.equal(playtime(null, null, NOW).launches, null);
});

const ctx = (mode: TelemetryContext['mode']): TelemetryContext => ({ mode, vehicle_type: null, ship: null, master: null, since: NOW / 1000 - 300 });
const log = (written: number | null): Pick<GameLogView, 'log_written_ms'> => ({ log_written_ms: written });

test('awayView: closed, menu, loading, arena, and null in the PU', () => {
  const base = { context: ctx('onfoot'), place: 'pu' as const, gamelog: log(NOW - MIN), liveFrame: true, now: NOW };
  assert.equal(awayView(base), null, 'in the PU');
  assert.equal(awayView({ ...base, context: ctx('menu') }), 'menu');
  assert.equal(awayView({ ...base, context: ctx('loading') }), 'loading');
  assert.equal(awayView({ ...base, place: 'arena' }), 'arena');
  // Closed: no live frame and the log quiet for over five minutes.
  assert.equal(awayView({ ...base, liveFrame: false, gamelog: log(NOW - CLOSED_LOG_AGE_MS - 1) }), 'closed');
  assert.equal(awayView({ ...base, liveFrame: false, gamelog: log(NOW - CLOSED_LOG_AGE_MS) }), null, 'not yet');
  assert.equal(awayView({ ...base, liveFrame: true, gamelog: log(NOW - 10 * CLOSED_LOG_AGE_MS) }), null, 'a live frame says it runs');
  assert.equal(awayView({ ...base, liveFrame: false, gamelog: log(null) }), null, 'no file time (the mock)');
  assert.equal(awayView({ ...base, liveFrame: false, gamelog: null, context: null }), null, 'no stream at all: the setup standby');
  // A stale context without a live frame is not the menu.
  assert.equal(awayView({ ...base, liveFrame: false, context: ctx('menu') }), null);
  // The fold's menu place is not a match.
  assert.equal(awayView({ ...base, place: 'menu' }), null);
  assert.equal(awayView({ ...base, liveFrame: false, context: null, gamelog: null, place: 'menu' }), null);
});

test('awayShown: the setup hero wins with an action or a problem; closed only replaces plain waiting with the line set', () => {
  const at = (phase: PagePhase, line: CvarState | null, reason?: string) => ({ phase, hero: statusHero(phase, line, reason), inShip: false });
  assert.equal(awayShown('closed', at('waiting', 'set')), true, 'waiting for the game, line set');
  assert.equal(awayShown('closed', at('waiting', 'missing')), false, 'one line is missing: its Settings button stays');
  assert.equal(awayShown('closed', at('waiting', null)), false, 'line not known: the steps stay');
  assert.equal(awayShown('closed', at('no_schema', 'set', 'mock')), false, 'cannot read this build: Start stays');
  assert.equal(awayShown('closed', at('unreachable', 'set', 'mock')), false, 'cannot reach the game');
  assert.equal(awayShown('closed', at('stopped', 'set')), false, 'stopped: Start stays');
  assert.equal(awayShown('closed', at('connecting', 'set')), false);
  assert.equal(awayShown('closed', { phase: 'on_foot', hero: null, inShip: false }), true);
  assert.equal(awayShown('menu', { phase: 'on_foot', hero: null, inShip: false }), true);
  assert.equal(awayShown('loading', { phase: 'in_ship', hero: null, inShip: true }), false, 'not over a ship');
  assert.equal(awayShown(null, at('waiting', 'set')), false);
  // The Live screen and the telemetry display share this rule (createTelemetryView).
  const view = readFileSync(new URL('../src/lib/stores/telemetryView.svelte.ts', import.meta.url), 'utf8');
  assert.match(view, /!awayShown\(k, \{ phase, hero, inShip \}\)\) return null/);
});

test('the away block: "unknown" without data, never 0; the last session only when known', () => {
  const empty = awayBlock('closed', { since_ms: null, summary: null, wallet: null, stints: null, complete: null, usage: null, now: NOW });
  assert.equal(empty.title, 'The game is closed');
  assert.equal(empty.since, null);
  assert.deepEqual(empty.last, []);
  assert.deepEqual(
    empty.totals.map((i) => i.text),
    [UNKNOWN, UNKNOWN, UNKNOWN, UNKNOWN],
  );
  const full = awayBlock('menu', {
    since_ms: NOW - 12 * MIN - 3000,
    summary: { play_s: 3600 + 120 },
    wallet: { net: 12_500, partial: true },
    stints: [stint(NOW - 100 * MIN, 30), stint(NOW - 60 * MIN, 50)],
    complete: 7,
    usage: totals({ ships: [ship('MOCK_Fighter', 'pilot', 'Pilot', 370, 9), ship('MOCK_Hauler', 'pilot', null, 30)] }),
    now: NOW,
  });
  assert.equal(full.title, 'Main menu');
  assert.equal(full.since, 'For 12m 03s');
  assert.deepEqual(
    full.last.map((i) => [i.id, i.text]),
    [
      ['played', '1h 02m'],
      ['net', '+12,500 aUEC (partial)'],
    ],
  );
  assert.deepEqual(
    full.totals.map((i) => i.text),
    ['1h 20m', '2', '7', 'MOCK Fighter (6h 10m)'],
  );
  assert.equal(awayBlock('loading', { since_ms: null, summary: null, wallet: null, stints: [], complete: 0, usage: null, now: NOW }).totals[2]!.text, '0', 'a read history with none completed is 0');
  // A most-flown ship with no seat time yet is not named, and a start in the future is no duration.
  const odd = awayBlock('menu', { since_ms: NOW + MIN, summary: null, wallet: null, stints: null, complete: null, usage: totals({ ships: [ship('MOCK_Fighter', 'pilot', 'Pilot', 0, 3)] }), now: NOW });
  assert.equal(odd.since, null);
  assert.equal(odd.totals[3]!.text, UNKNOWN);
});

test('the away block\'s completed count follows the run history: read again on a new revision and on going away', () => {
  assert.deepEqual(historyCounts(null), { runs: 0, complete: 0 });
  const run = (result: string) => ({ result }) as never;
  assert.deepEqual(historyCounts({ items: [run('complete'), run('fail'), run('complete')] }), { runs: 3, complete: 2 });
  // The key moves with the revision (a run ended, a Clear) and when you go away, not with the kind of away.
  assert.notEqual(historyReadKey(4, null), historyReadKey(5, null));
  assert.notEqual(historyReadKey(4, null), historyReadKey(4, 'closed'));
  assert.equal(historyReadKey(4, 'menu'), historyReadKey(4, 'closed'));
  // The screen reads it with that key, not once on open, and the stats panel hands back the completed count.
  // (createTelemetryView, shared by the Live screen and the telemetry display).
  const screen = readFileSync(new URL('../src/components/screens/TelemetryScreen.svelte', import.meta.url), 'utf8');
  const view = readFileSync(new URL('../src/lib/stores/telemetryView.svelte.ts', import.meta.url), 'utf8');
  assert.match(view, /historyReadKey\(missionsRev, awayKind\)/);
  assert.match(screen, /savedComplete = c\.complete/);
  assert.doesNotMatch(screen, /onMount\(\(\) => \{[^}]*missionHistory/s);
  assert.doesNotMatch(view, /onMount\(\(\) => \{[^}]*missionHistory/s);
  const panel = readFileSync(new URL('../src/components/telemetry/MissionStatsPanel.svelte', import.meta.url), 'utf8');
  assert.match(panel, /onruns\?\.\(historyCounts\(h\)\)/);
});

test('the Sessions card says its Clear empties the Play time and Ships totals too, and those cards say how they are cleared', () => {
  const read = (f: string) => readFileSync(new URL(`../src/components/telemetry/${f}`, import.meta.url), 'utf8');
  const sessions = read('SessionsPanel.svelte');
  assert.match(sessions, /Clear also empties the Play time and Ships totals\./);
  assert.match(sessions, /confirmLabel="Clear history and totals\?"/);
  assert.match(read('PlaytimePanel.svelte'), /Clear on the Sessions card empties these/);
  assert.match(read('ShipsPanel.svelte'), /Clear on the Sessions card empties them/);
});

test('the away card announces its state only, not the duration that moves every 15 s', () => {
  const src = readFileSync(new URL('../src/components/telemetry/AwayCard.svelte', import.meta.url), 'utf8');
  const markup = src.slice(src.indexOf('</script>'));
  assert.equal(markup.match(/aria-live/g)?.length, 1, 'one live region');
  assert.match(markup, /<div role="status" aria-live="polite"><h2[^>]*>\{block\.title\}<\/h2><\/div>/);
});

test('the arena chip: mode and map, this match\'s deaths and ships lost', () => {
  assert.equal(arenaChip(null), null);
  assert.deepEqual(arenaChip({ mode: 'Mock Mode', map: 'Mock Arena', since_ms: NOW, deaths: 1, ships_lost: 2 }), { text: 'Arena Commander: Mock Mode · Mock Arena', counts: '1 death, 2 ships lost' });
  assert.equal(arenaChip({ mode: null, map: null, since_ms: null, deaths: 0, ships_lost: 0 })!.text, 'Arena Commander');
});

async function mock(extra: Partial<TelemetryMockData>) {
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame as TelemetryEvent, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, usage: samples.telemetry_usage, missions: samples.telemetry_missions_joined, missionCooldowns: samples.telemetry_mission_cooldowns, ...extra };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw new Error(`${c}: ${msg}`);
    },
    log: () => {},
    every: () => () => {},
  });
  const ptu = samples.telemetry_status.channels.find((c: { offered: boolean }) => c.offered);
  await m.handlers.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 50051, triggers: false, record: false, gamelog: true, people: false, sessions: true, missions: true }, replace_other: false } });
  await m.handlers.telemetry_start({ req: ptu });
  return m.handlers;
}

test('the mock: the Rust totals, emptied by the shard history Clear; the closed demo', async () => {
  const h = await mock({});
  const u = (await h.telemetry_usage({})) as TelemetryUsage;
  assert.deepEqual([u.usage.launches, u.usage.arena_matches, u.usage.ships.length], [14, 3, 4]);
  assert.deepEqual(
    shipRows(u.usage.ships).map((r) => r.name),
    ['MOCK Fighter', 'MOCK Hauler', 'MOCK Gunship'],
  );
  await h.telemetry_sessions_clear({});
  const after = (await h.telemetry_usage({})) as TelemetryUsage;
  assert.deepEqual([after.usage.launches, after.usage.ships.length], [0, 0]);
  assert.ok(after.revision > u.revision && after.usage.since_ms !== null);
  const closed = await mock({ awayDemo: 'closed' });
  const g = (await closed.telemetry_gamelog({})) as GameLogView;
  assert.equal(awayView({ context: null, place: null, gamelog: g, liveFrame: false, now: Date.now() }), 'closed');
});

test('the mock: the menu and loading demos stream frames with that context and no ship', async () => {
  for (const kind of ['menu', 'loading'] as const) {
    const ticks: (() => void)[] = [];
    const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame as TelemetryEvent, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, awayDemo: kind };
    const m = createTelemetryMock(data, {
      fail: (c, msg) => {
        throw new Error(`${c}: ${msg}`);
      },
      log: () => {},
      every: (_ms, f) => {
        ticks.push(f);
        return () => {};
      },
    });
    const seen: TelemetryEvent[] = [];
    m.onTelemetry((e) => seen.push(e));
    const ptu = samples.telemetry_status.channels.find((c: { offered: boolean }) => c.offered);
    await m.handlers.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 50051, triggers: false, record: false, gamelog: true, people: false, sessions: true, missions: false }, replace_other: false } });
    await m.handlers.telemetry_start({ req: ptu });
    for (const f of ticks) f();
    for (const f of ticks) f();
    const fr = seen.find((e) => e.frame);
    assert.ok(fr?.frame && fr.context, kind);
    assert.equal(fr.context.mode, kind);
    assert.equal(fr.frame.snapshot.ship, null);
    assert.equal(awayView({ context: fr.context, place: null, gamelog: null, liveFrame: true, now: Date.now() }), kind);
  }
});

test('usageHeld: a fresh or cleared file holds nothing', async () => {
  const { usageHeld } = await import('../src/lib/usage.ts');
  assert.equal(usageHeld(null), false);
  assert.equal(usageHeld(totals({ launches: 0, menu_s: 0, arena_s: 0, arena_matches: 0 })), false);
  assert.equal(usageHeld(totals({ launches: 0, menu_s: 0, arena_s: 0, arena_matches: 0, ships: [ship('MOCK_Fighter', 'pilot', null, 0, 1)] })), true);
  assert.equal(usageHeld(totals()), true);
});
