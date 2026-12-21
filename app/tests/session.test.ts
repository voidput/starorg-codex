// Live telemetry -> Session (src/lib/session.ts, package C): the session card's texts with
// missing values, the debug values, this shard's visits, the timeline's two views, the renamed
// tab and the TS mock's summary. Synthetic rows only.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { arenaText, lastDisconnect, netItems, sessionItems, shardVisits, shardVisitText, timelineRows, TIMELINE_VIEW, UNKNOWN } from '../src/lib/session.ts';
import { parseTab, TELEMETRY_TABS } from '../src/lib/telemetry.ts';
import { createTelemetryMock, summaryAt, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { GameLogView, MissionsView, TelemetryEvent, TelemetryStint, TimelineKind } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const NOW = Date.UTC(2026, 10, 20, 12, 0, 0);
const MIN = 60_000;

function view(): MissionsView {
  return structuredClone(samples.telemetry_missions) as MissionsView;
}

const item = (items: { id: string; text: string; note: string | null }[], id: string) => items.find((i) => i.id === id)!;

test('the session card: money and the rate read "unknown" without a wallet change, never 0', () => {
  const v = view();
  v.wallet = { net: null, income: null, spent: null, partial: true, series: [], mission_income: null, payouts: {} };
  v.summary = { ...v.summary, play_s: null, rate_h: null };
  const items = sessionItems(v);
  for (const id of ['played', 'net', 'earned', 'spent', 'rate', 'income']) assert.equal(item(items, id).text, UNKNOWN, id);
  assert.equal(item(items, 'net').note, null, 'no "partial" on an unknown');
  assert.deepEqual(sessionItems(null), []);
});

test('the session card: the rate from 15 minutes, partial and estimate notes, counts', () => {
  const v = view();
  v.wallet = { ...v.wallet, net: 30_000, income: 31_000, spent: 1_000, partial: true, mission_income: 25_000 };
  v.summary = { ...v.summary, play_s: 600, rate_h: null, blueprints: 2, blueprint_names: ['Mock Blueprint A'], ships_lost: 1, ships_disabled: 1 };
  v.session.counts = { ...v.session.counts, accepted: 5, complete: 3 };
  let items = sessionItems(v);
  assert.equal(item(items, 'rate').text, 'after 15 min');
  assert.equal(item(items, 'net').note, 'partial');
  assert.equal(item(items, 'income').text, 'about 25,000 aUEC');
  assert.equal(item(items, 'income').note, 'estimate');
  assert.equal(item(items, 'missions').text, '3 of 5');
  assert.equal(item(items, 'blueprints').text, '2');
  assert.equal(items.find((i) => i.id === 'blueprints')!.sub, 'Mock Blueprint A');
  assert.equal(item(items, 'ships').text, '1 / 1');
  assert.equal(item(items, 'played').text, '10m 00s');
  v.summary.rate_h = 45_000;
  items = sessionItems(v);
  assert.equal(item(items, 'rate').text, '+45,000 aUEC an hour');
  v.session.counts = { ...v.session.counts, accepted: 0, complete: 0 };
  assert.equal(item(sessionItems(v), 'missions').text, '0');
});

test('the debug values show only when present', () => {
  assert.deepEqual(netItems(null), []);
  assert.deepEqual(
    netItems({ ping_ms: 48, packet_loss_pct: 0.2, server_fps: 28.5 }).map((i) => i.text),
    ['48 ms', '0.2%', '28.5 fps'],
  );
  assert.deepEqual(netItems({ ping_ms: null, packet_loss_pct: 0, server_fps: null }).map((i) => i.id), ['loss']);
});

function stint(joined: number, shard: string, instance?: string): TelemetryStint {
  return { channel: 'PTU', build: null, shard, shard_short: null, region_code: null, region: null, log_started: null, joined_ms: joined, left_ms: joined + 10 * MIN, left_reason: 'leave', uptime_s: 600, systems: [], disconnects: 0, dropped: false, ...(instance ? { instance } : {}) };
}

test('shardVisits: first visit, same instance, replaced, no instance', () => {
  const cur = stint(NOW - 5 * MIN, 'mock_a', 'aaaaaaaaaaaa');
  assert.equal(shardVisits([], null), null);
  assert.deepEqual(shardVisits([stint(NOW - 60 * MIN, 'mock_b')], cur), { visit: 1, lastHereMs: null, instance: null });
  const items = [stint(NOW - 200 * MIN, 'mock_a', 'bbbbbbbbbbbb'), stint(NOW - 100 * MIN, 'mock_a', 'aaaaaaaaaaaa'), stint(NOW - 50 * MIN, 'mock_b')];
  const same = shardVisits(items, cur)!;
  assert.deepEqual(same, { visit: 3, lastHereMs: NOW - 90 * MIN, instance: 'same' });
  assert.deepEqual(shardVisitText(same, NOW), { visit: 'Visit 3', last: 'last here 1 h 30 min ago', instance: 'Same server as 1 h 30 min ago' });
  const replaced = shardVisits(items, { ...cur, instance: 'cccccccccccc' })!;
  assert.equal(replaced.instance, 'replaced');
  assert.equal(shardVisitText(replaced, NOW)!.instance, 'Replaced since your last visit');
  const { instance: _none, ...noInstance } = cur;
  assert.equal(shardVisits(items, noInstance)!.instance, null, 'nothing is said without an instance');
  assert.equal(shardVisits([stint(NOW - 100 * MIN, 'mock_a')], cur)!.instance, null);
  assert.equal(shardVisitText(shardVisits([], cur), NOW)!.visit, 'First visit');
  // The stay you are on, when it is in the saved list too, is not an earlier visit.
  assert.deepEqual(shardVisits([cur], cur), { visit: 1, lastHereMs: null, instance: null });
  assert.equal(shardVisits([...items, cur], cur)!.visit, 3);
});

test('the last disconnect in words', () => {
  const s = { disconnects: 1, last_disconnect_reason: 'Timed out', last_disconnect_cause: 30000, last_disconnect_expected: false, last_disconnect_uptime_s: 3600, last_disconnect_at_ms: NOW - 2 * MIN };
  assert.equal(lastDisconnect(s, NOW), 'dropped · Timed out · code 30000 · connected for 1h 00m · 2 min ago');
  assert.equal(lastDisconnect({ ...s, disconnects: 0 }, NOW), null);
  assert.equal(lastDisconnect({ ...s, last_disconnect_expected: true, last_disconnect_cause: null, last_disconnect_uptime_s: null, last_disconnect_at_ms: null }, NOW), 'your own exit · Timed out');
});

test('the timeline: highlights from the session, all from the log, every kind labelled', () => {
  const v = view();
  const log = samples.telemetry_gamelog as GameLogView;
  const h = timelineRows('highlights', v.summary, log);
  assert.ok(h.length > 0 && h.length <= 60);
  assert.equal(h[0]!.text, v.summary.timeline[0]!.text);
  assert.ok(h.some((r) => r.auec !== null && r.auec > 0), 'income carries its amount');
  assert.ok(h.some((r) => r.label === 'Spent' && r.auec !== null && r.auec < 0), 'spend reads below 0');
  const all = timelineRows('all', v.summary, log);
  assert.equal(all.length, Math.min(100, log.events.length));
  assert.ok(all.every((r) => r.auec === null));
  assert.deepEqual(timelineRows('highlights', null, log), []);
  assert.deepEqual(timelineRows('all', v.summary, null), []);
  const kinds: TimelineKind[] = ['join', 'shard', 'accept', 'end', 'income', 'spend', 'disconnect', 'blueprint', 'death', 'ship', 'arena', 'refinery'];
  for (const k of kinds) assert.ok(TIMELINE_VIEW[k].label.length > 0, k);
});

test('the route age shows on the route event of the All view', () => {
  const log = structuredClone(samples.telemetry_gamelog) as GameLogView;
  const t = 1_000_000;
  log.events = [{ seq: 1, kind: 'qt_route', t_ms: t, detail: 'Quantum route to Mock_Station_Alpha (AEGS Gladius)', data: null }];
  log.signals.qt = { ...log.signals.qt, state: 'routed', since_ms: t };
  log.last_line_ms = t + 90_000;
  assert.equal(timelineRows('all', null, log)[0]!.text, 'Quantum route to Mock_Station_Alpha (AEGS Gladius) (route 1 min old)');
});

test('arena text', () => {
  assert.equal(arenaText(null), null);
  assert.equal(arenaText({ mode: 'Free Flight', map: 'Mock Arena', since_ms: null, deaths: 0, ships_lost: 0 }), 'Free Flight · Mock Arena');
  assert.equal(arenaText({ mode: null, map: null, since_ms: null, deaths: 0, ships_lost: 0 }), 'Arena Commander');
});

test('the Session tab keeps the id events', () => {
  assert.equal(parseTab('events'), 'events');
  assert.equal(TELEMETRY_TABS.find((t) => t.id === 'events')!.label, 'Session');
});

test('summaryAt runs the play time on and the rate from 15 minutes, as the Rust view', () => {
  const s = view().summary;
  assert.deepEqual([summaryAt(s, NOW - 10 * MIN, 5000, NOW).play_s, summaryAt(s, NOW - 10 * MIN, 5000, NOW).rate_h], [600, null]);
  const r = summaryAt(s, NOW - 30 * MIN, 5000, NOW);
  assert.deepEqual([r.play_s, r.rate_h], [1800, 10_000]);
  assert.equal(summaryAt(s, null, 5000, NOW).play_s, null);
  assert.equal(summaryAt(s, NOW - 30 * MIN, null, NOW).rate_h, null);
});

test('the samples carry the summary, the debug values and an instance; no balance', () => {
  const v = view();
  assert.deepEqual(v.net, { ping_ms: 48, packet_loss_pct: 0.2, server_fps: 28.5 });
  assert.equal(v.summary.last_place, 'Mock Outpost');
  assert.equal(v.summary.blueprints, 2);
  assert.ok((samples.telemetry_gamelog as GameLogView).stint?.instance);
  assert.ok(!JSON.stringify(v.summary).includes('balance'));
});

const ptu = { install: 'inst-7f3a', channel: 'PTU' };

async function demo(extra: Partial<TelemetryMockData>) {
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: samples.telemetry_event_frame as TelemetryEvent, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, missions: samples.telemetry_missions_joined, missionCooldowns: samples.telemetry_mission_cooldowns, ...extra };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw new Error(`${c}: ${msg}`);
    },
    log: () => {},
    every: () => () => {},
  });
  const h = m.handlers;
  await h.telemetry_configure({ req: { target: ptu, settings: { enabled: true, port: 50051, triggers: false, record: false, gamelog: true, people: false, sessions: false, missions: true }, replace_other: false } });
  await h.telemetry_start({ req: ptu });
  return (await h.telemetry_missions({})) as MissionsView;
}

test('the mock: the summary runs on to now, and the arena and bad demo states', async () => {
  const before = Date.now();
  const v = await demo({ missionsNow: true });
  assert.ok(v.summary.timeline.length > 0);
  assert.ok(v.summary.timeline.every((e) => e.t_ms === null || (e.t_ms > before - 3 * 3600_000 && e.t_ms <= Date.now())), 'moved to now');
  assert.ok(v.summary.play_s !== null && v.session.start_ms !== null);
  assert.ok(Math.abs(v.summary.play_s - (Date.now() - v.session.start_ms) / 1000) < 5, 'to now');
  const arena = await demo({ missionsNow: true, missionsDemo: 'arena' });
  assert.equal(arena.place, 'arena');
  assert.equal(arenaText(arena.summary.arena), 'Mock Mode · Mock Arena');
  assert.deepEqual(arena.active, []);
  const bad = await demo({ missionsDemo: 'bad' });
  assert.equal(bad.summary.disconnects, 1);
  assert.ok(bad.summary.timeline.some((e) => e.kind === 'disconnect'));
  assert.ok(bad.summary.timeline.every((e, i, a) => i === 0 || (a[i - 1]!.t_ms ?? 0) >= (e.t_ms ?? 0)), 'newest first');
  assert.deepEqual(netItems(bad.net).map((i) => i.text), ['450 ms', '5.5%', '4.2 fps']);
  const empty = await demo({ missionsDemo: 'empty' });
  assert.deepEqual([empty.summary.blueprints, empty.net], [0, null]);
});
