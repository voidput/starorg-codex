// Live telemetry (experimental): the screen's logic (src/lib/telemetry.ts) against the Rust
// mock's samples, and the TS mock's stream and trigger gate (mock-telemetry.ts) against the
// Rust mock's answers. Synthetic data only. Run: npm test.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  LEFT_REASON,
  Latest,
  CONTROL_GROUP_LABEL,
  SERIES,
  annunciators,
  at,
  barScale,
  barWidth,
  clock,
  clockText,
  contextWord,
  controlChip,
  controlIndex,
  durationText,
  eventLabel,
  eventTone,
  faceLabels,
  fixed,
  gate,
  groupActions,
  groupPeople,
  humanName,
  inspectorText,
  latestValue,
  linkView,
  mergeHistory,
  needsConfirm,
  pct,
  pctDown,
  pctDownValue,
  recentEvents,
  recordingText,
  regionOf,
  sequencer,
  seriesRange,
  sessionFilters,
  sessionRows,
  sessionStep,
  sessionsReload,
  snapshotFromRaw,
  sparkPath,
  systems,
  telemetryTarget,
  triggerText,
  whereText,
  windowStats,
  GAMELOG_LOCAL,
  TELEMETRY_LOCAL,
  isLow,
  pagePhase,
  sectionPlan,
  shipLabel,
  sortWarnings,
  statusHero,
  type Annunciator,
  type PagePhase,
  pressWord,
} from '../src/lib/telemetry.ts';
import type { TelemetryControlGroup, TelemetryControlState } from '../src/lib/contract/telemetry.ts';
import { createTelemetryMock, mockFrame, stamp, type TelemetryMockData } from '../src/lib/contract/mock-telemetry.ts';
import type { CvarState, LinkStatus, GameLogView, MissionCooldowns, MissionsView, TelemetryMissionHistory, TelemetryActions, TelemetrySessions, TelemetryEvent, TelemetryHistory, TelemetryRecordings, TelemetryStatus, TelemetryTriggerResult } from '../src/lib/contract/telemetry.ts';

const samples = JSON.parse(readFileSync(new URL('../src/lib/contract/samples.gen.json', import.meta.url), 'utf8'));
const frameEv = samples.telemetry_event_frame as TelemetryEvent;
const frame = frameEv.frame!;

class Fail extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

test('the TS snapshot reads a frame exactly as the Rust one', () => {
  assert.deepEqual(snapshotFromRaw(frame.raw), frame.snapshot);
  assert.equal(frame.snapshot.ship?.name, 'Mock Gladius');
  // A frame outside a vehicle and a FLT_MAX "no body" value.
  const onFoot = snapshotFromRaw({ actor: { vitals: { heart_rate: 3.4e38, gravity: 1 } } });
  assert.equal(onFoot.ship, null);
  assert.equal(onFoot.vitals.heart_rate, null);
  assert.equal(onFoot.vitals.gravity, 1);
  assert.equal(at(frame.raw, 'vehicle.state.name'), 'Mock Gladius');
  assert.equal(at(frame.raw, 'vehicle.nope.deeper'), undefined);
});

test('progress percent is cut, not rounded: 100% only when done', () => {
  assert.equal(pctDown(0.996), '99%');
  assert.equal(pctDown(0.9999999), '99%');
  assert.equal(pctDown(1), '100%');
  assert.equal(pctDown(0), '0%');
  assert.equal(pctDown(0.004), '0%');
  // Floating point: 0.29 * 100 is 28.999...; still 29.
  assert.equal(pctDown(0.29), '29%');
  assert.equal(pctDown(0.57), '57%');
  assert.equal(pctDown(1.7), '100%', 'clamped above');
  assert.equal(pctDown(-0.2), '0%', 'clamped below');
  assert.equal(pctDown(null), '—');
  assert.equal(pctDown(undefined), '—');
  assert.equal(pctDown(Number.NaN), '—');
  assert.equal(pctDownValue(0.996), 99);
  assert.equal(pctDownValue(null), null);
  // `pct` still rounds (fuel, shields, hull).
  assert.equal(pct(0.996), '100%');
});

test('the cockpit quantum strip cuts its spool and calibration percent', () => {
  const src = readFileSync(new URL('../src/components/telemetry/QuantumStrip.svelte', import.meta.url), 'utf8');
  assert.match(src, /pctDown\(b\.v\)/);
  assert.ok(!/\bpct\(/.test(src), 'no rounded percent for progress');
  assert.ok(!/Math\.round\(b\.v/.test(src), 'aria-valuenow is cut too');
});

test('readouts: percent, fixed, bars and face labels', () => {
  assert.equal(pct(0.8234), '82%');
  assert.equal(pct(null), '—');
  assert.equal(fixed(1234.5, 0, 'm/s'), '1,235 m/s');
  assert.equal(fixed(undefined), '—');
  assert.equal(barWidth(1.7), '100.0%');
  assert.equal(barWidth(-1), '0.0%');
  // The same fill as a scale (the bars move by transform, never by width): 0..1, 3 places.
  assert.equal(barScale(1.7), 1);
  assert.equal(barScale(-1), 0);
  assert.equal(barScale(null), 0);
  assert.equal(barScale(undefined), 0);
  assert.equal(barScale(Number.NaN), 0);
  assert.equal(barScale(0.12345), 0.123);
  assert.deepEqual(faceLabels(1), ['ALL']);
  assert.deepEqual(faceLabels(4), ['Front', 'Back', 'Left', 'Right']);
  assert.deepEqual(faceLabels(3), ['F1', 'F2', 'F3']);
  assert.equal(humanName('v_power_toggle_shields'), 'Shields');
  assert.equal(humanName('spaceship_power'), 'Power');
  assert.equal(humanName('spaceship_unknown_thing'), 'Spaceship unknown thing');
});

test('every link state has words, and a stopped stream says so', () => {
  const states = ['disabled', 'connecting', 'connected', 'game_not_running', 'unreachable', 'no_schema'] as const;
  for (const s of states) {
    const v = linkView(s === 'unreachable' || s === 'no_schema' ? { state: s, reason: 'x' } : { state: s }, true);
    assert.ok(v.label, s);
  }
  assert.equal(linkView({ state: 'no_schema', reason: 'no exe' }, true).detail, 'no exe');
  assert.equal(linkView({ state: 'disabled' }, false).label, 'Stopped');
});

test('systems and annunciators come from the frame', () => {
  const sys = Object.fromEntries(systems(frame.raw).map((s) => [s.id, s]));
  assert.equal(sys.lights!.on, true);
  assert.equal(sys.gear!.text, 'UP');
  // power switches moved to the "Off:" list
  assert.equal(sys.engines, undefined);
  assert.equal(systems({}).every((s) => s.on === null), true, 'a build without the fields shows dashes');
  const low = structuredClone(frame);
  low.snapshot.ship!.hydrogen_fuel = 0.05;
  low.snapshot.vitals.oxygen = 0.1;
  (low.raw.vehicle as { state: { power: { shield_generators: boolean } } }).state.power.shield_generators = false;
  const ids = annunciators(low.snapshot, low.raw).map((a) => a.id);
  assert.deepEqual(ids, ['oxygen', 'fuel', 'shields-off']);
});

test('actions group by category', () => {
  const a = samples.telemetry_actions as TelemetryActions;
  const g = groupActions(a.actions);
  assert.deepEqual(
    g.map((x) => x.category),
    [...new Set(a.actions.map((x) => x.category))].sort(),
  );
});

// Control states come resolved from Rust (telemetry_control_states); the panel only words them.
const cstate = (over: Partial<TelemetryControlState>): TelemetryControlState => ({
  action_name: 'v_toggle_landing_system', group: 'gear', text: 'DOWN', tone: 'caution', on: true, lit: false,
  caution: true, verified: true, available: true, reason: null, ...over,
});
const cgroup = (over: Partial<TelemetryControlGroup>): TelemetryControlGroup => ({
  id: 'gear', kind: 'enum', verified: true, note: null, known_issue: null, ...over,
});

test('a control chip reads "Group · STATE" and keeps the caution tone', () => {
  const c = controlChip(cstate({}), cgroup({}));
  assert.deepEqual(c, { text: 'Gear · DOWN', tone: 'caution', unverified: false, gated: false, note: null });
  assert.equal(controlChip(undefined, undefined), null, 'stateless or unmapped: no chip');
  const lit = controlChip(cstate({ action_name: 'v_lights', group: 'lights', text: 'ON', tone: 'lit', caution: false, lit: true }), undefined);
  assert.equal(lit?.text, 'Lights · ON');
  assert.equal(lit?.tone, 'lit');
});

test('unknown state is N/A in a neutral tone, unverified groups carry the marker', () => {
  const na = controlChip(cstate({ action_name: 'v_vtol_on', group: 'vtol', text: 'N/A', tone: 'na', on: null, caution: false, verified: false, available: false, reason: 'absent' }), cgroup({ id: 'vtol', verified: false }));
  assert.equal(na?.text, 'VTOL · N/A');
  assert.equal(na?.tone, 'na');
  assert.equal(na?.unverified, true);
  assert.equal(na?.gated, false);
});

test('a missing capability is labelled, not locked, and notes carry known issues', () => {
  const m = controlChip(cstate({ action_name: 'v_set_mining_mode', group: 'operator', text: 'NO MINING', tone: 'na', on: null, caution: false, available: false, reason: 'no mining' }), cgroup({ id: 'operator', note: 'Seen live.' }));
  assert.equal(m?.text, 'Operator · NO MINING');
  assert.equal(m?.gated, true);
  assert.match(m?.note ?? '', /no mining on this ship; the button still sends/);
  assert.match(m?.note ?? '', /Seen live\./);
  const noData = controlChip(cstate({ text: 'NO DATA', tone: 'na', available: false, reason: 'no data' }), undefined);
  assert.equal(noData?.gated, false);
  const doors = cgroup({ id: 'doors', known_issue: 'Remote trigger returns FAILED.' });
  const parked = controlChip(cstate({ action_name: 'v_open_all_doors', group: 'doors', text: 'OPEN' }), doors, true);
  assert.equal(parked?.text, 'Doors · N/A');
  assert.equal(parked?.tone, 'na');
  assert.match(parked?.note ?? '', /until Refresh.*Remote trigger returns FAILED/);
  assert.equal(Object.keys(CONTROL_GROUP_LABEL).length, 35);
});

test('press feedback words, FAILED on a known issue reads UNSUPPORTED', () => {
  const r = (status: string | null, extra: { refused?: unknown; error?: string | null } = {}) => ({ outcome: status ? { status } : null, refused: extra.refused ?? null, error: extra.error ?? null });
  assert.deepEqual(pressWord(r('OK'), false), { text: 'SENT', ok: true });
  assert.deepEqual(pressWord(r('FAILED'), true), { text: 'UNSUPPORTED', ok: false });
  assert.deepEqual(pressWord(r('FAILED'), false), { text: 'FAILED', ok: false });
  assert.deepEqual(pressWord(r('RATE_LIMITED'), false), { text: 'TOO SOON', ok: false });
  assert.deepEqual(pressWord(r('MAP_INACTIVE'), false), { text: 'MAP INACTIVE', ok: false });
  assert.deepEqual(pressWord(r(null, { refused: { reason: 'disabled' } }), false), { text: 'REFUSED', ok: false });
  assert.deepEqual(pressWord(r(null, { error: 'x' }), false), { text: 'NO ANSWER', ok: false });
  assert.deepEqual(controlIndex(null).byAction.size, 0);
});

test('only a dangerous press asks first, every time', () => {
  const d = ['v_self_destruct'];
  assert.equal(needsConfirm('v_lights', d, false), false);
  assert.equal(needsConfirm('v_lights', d, true), false);
  assert.equal(needsConfirm('v_self_destruct', d, false), true);
  assert.equal(needsConfirm('v_self_destruct', d, true), true);
  assert.equal(triggerText(samples.telemetry_trigger as TelemetryTriggerResult).ok, true);
  const refused = triggerText(samples.telemetry_trigger_refused as TelemetryTriggerResult);
  assert.equal(refused.ok, false);
  assert.match(refused.text, /^Not sent: this action needs a confirmation/);
  assert.match(triggerText({ outcome: { status: 'MAP_INACTIVE', message: '' }, refused: null, error: null }).text, /not available where you are/);
});

test('the inspector cuts long frames and follows at most once a second', () => {
  const big = Object.fromEntries(Array.from({ length: 500 }, (_, i) => [`k${i}`, i]));
  const v = inspectorText(big, 100);
  assert.equal(v.cut, true);
  assert.equal(v.text.split('\n').length, 100);
  assert.equal(inspectorText(frame.raw).cut, false);
  let now = 0;
  const g = gate(1000, () => now);
  assert.equal(g(), true);
  now = 500;
  assert.equal(g(), false);
  now = 1000;
  assert.equal(g(), true);
});

function mock(extra: Partial<TelemetryMockData> = {}) {
  const ticks: (() => void)[] = [];
  const logs: string[] = [];
  const data: TelemetryMockData = { status: samples.telemetry_status, actions: samples.telemetry_actions, frame: frameEv, recordings: samples.telemetry_recordings, alerts: samples.telemetry_alerts, gamelog: samples.telemetry_gamelog, sessions: samples.telemetry_sessions, missions: samples.telemetry_missions, controlStates: samples.telemetry_control_states, ...extra };
  const m = createTelemetryMock(data, {
    fail: (c, msg) => {
      throw new Fail(c, msg);
    },
    log: (msg) => logs.push(msg),
    every: (_ms, f) => {
      ticks.push(f);
      return () => ticks.splice(ticks.indexOf(f), 1);
    },
  });
  const events: TelemetryEvent[] = [];
  m.onTelemetry((e) => events.push(e));
  const tick = (n = 1) => {
    for (let i = 0; i < n; i++) for (const t of [...ticks]) t();
  };
  return { m, h: m.handlers, events, tick, logs, ticks };
}

const ptu = { install: 'inst-7f3a', channel: 'PTU' };
const live = { install: 'inst-7f3a', channel: 'LIVE' };
const on = (triggers: boolean, gamelog = false, people = false, sessions = false, missions = false) => ({ enabled: true, port: 2942, triggers, record: false, gamelog, people, sessions, missions });

test('the TS mock starts off, offers PTU only and answers like the Rust mock', async () => {
  const { h } = mock();
  const s = (await h.telemetry_status({})) as TelemetryStatus;
  assert.equal(s.settings.enabled, false);
  assert.deepEqual(s.settings, (samples.telemetry_status as TelemetryStatus).settings);
  await assert.rejects(async () => h.telemetry_configure({ req: { target: live, settings: on(false), replace_other: false } }), (e: Fail) => e.code === 'invalid' && /4\.10\.0/.test(e.message));
  await assert.rejects(async () => h.telemetry_start({ req: ptu }), (e: Fail) => e.code === 'invalid');
  const r = await h.telemetry_configure({ req: { target: ptu, settings: on(true), replace_other: false } });
  const rust = samples.telemetry_configure;
  assert.equal(r.telemetry_line?.outcome, rust.telemetry_line.outcome);
  assert.equal(r.triggers_line?.outcome, rust.triggers_line.outcome);
  const c = r.status.channels.find((x) => x.channel === 'PTU')!;
  assert.equal(c.telemetry_line.state, 'set');
  assert.equal(c.triggers_line.state, 'set');
});

test('the TS mock streams synthetic frames, and presses flip the lights', async () => {
  const { h, events, tick, ticks } = mock();
  await h.telemetry_configure({ req: { target: ptu, settings: on(false), replace_other: false } });
  const st = await h.telemetry_start({ req: ptu });
  assert.deepEqual(st.streaming, ptu);
  tick(3);
  assert.deepEqual(
    events.filter((e) => e.status).map((e) => e.status!.state),
    ['connecting', 'connected'],
  );
  const frames = events.filter((e) => e.frame);
  assert.equal(frames.length, 2);
  assert.equal(frames[0]!.session, st.session);
  assert.deepEqual(frames[0]!.frame!.snapshot, snapshotFromRaw(frames[0]!.frame!.raw));
  const press = (action: string, confirmed = true, hold_ms: number | null = null) => h.telemetry_trigger({ req: { action, hold_ms, confirmed } }) as TelemetryTriggerResult;
  assert.equal(press('v_lights').refused?.reason, 'disabled');
  await h.telemetry_configure({ req: { target: ptu, settings: on(true), replace_other: false } });
  assert.equal(press('v_lights').outcome?.status, 'OK');
  assert.equal(press('v_lights').refused?.reason, 'debounced');
  assert.equal(press('v_self_destruct', false).refused?.reason, 'needs_confirm');
  assert.equal(press('nope').refused?.reason, 'not_listed');
  assert.equal(press('toggle_flashlight', true, 500).refused?.reason, 'hold_not_allowed');
  tick();
  assert.equal(events.at(-1)!.frame!.snapshot.ship!.lights, false);
  // The mock's control states follow its presses (lights, gear, shields), so the buttons confirm.
  const lightsNow = async () => (await h.telemetry_control_states({})).controls.filter((c) => c.group === 'lights').map((c) => [c.action_name, c.text, c.on, c.lit]);
  assert.deepEqual(await lightsNow(), [
    ['v_lights', 'OFF', false, false],
    ['v_lights_on', 'OFF', false, false],
    ['v_lights_off', 'OFF', false, true],
  ]);
  // Off stops the stream and releases the lines.
  const off = await h.telemetry_configure({ req: { target: null, settings: { enabled: false, port: 2942, triggers: false, record: false, gamelog: false, people: false, sessions: false, missions: false }, replace_other: false } });
  assert.equal(off.status.streaming, null);
  assert.equal(ticks.length, 0);
});

test('a synthetic frame keeps the template and moves its values', () => {
  const a = mockFrame(frame.raw, 1, 0, { lights: false, gear: true, shields: true }, 1);
  const b = mockFrame(frame.raw, 2, 10, { lights: false, gear: true, shields: true }, 2);
  assert.equal(a.snapshot.ship?.gear, 'DEPLOYED');
  assert.equal(a.snapshot.ship?.lights, false);
  assert.notEqual(a.snapshot.ship?.speed, b.snapshot.ship?.speed);
  assert.equal(at(a.raw, 'actor.state.seat_name'), at(frame.raw, 'actor.state.seat_name'), 'fields the generator does not move stay');
});

test('a newer stream clears the old frame; older events are dropped', () => {
  assert.equal(sessionStep(3, 2), 'stale');
  assert.equal(sessionStep(3, 3), 'same');
  assert.equal(sessionStep(3, 4), 'new');
});

test('the telemetry channel: picked, streaming, the one with the line, the app channel, the first', () => {
  const ch = (channel: string, state = 'missing') => ({ install: 'i', channel, telemetry_line: { state } });
  const offered = [ch('LIVE'), ch('PTU', 'set'), ch('TECH')];
  assert.equal(telemetryTarget(offered, 'i/TECH', { install: 'i', channel: 'LIVE' }, 'i/LIVE')?.channel, 'TECH');
  assert.equal(telemetryTarget(offered, null, { install: 'i', channel: 'LIVE' }, 'i/TECH')?.channel, 'LIVE');
  assert.equal(telemetryTarget(offered, null, null, 'i/TECH')?.channel, 'PTU', 'the channel that has the line beats the app channel');
  assert.equal(telemetryTarget([ch('LIVE'), ch('TECH')], null, null, 'i/TECH')?.channel, 'TECH');
  assert.equal(telemetryTarget([ch('LIVE'), ch('TECH')], 'i/GONE', null, null)?.channel, 'LIVE');
  assert.equal(telemetryTarget([], 'i/PTU', null, null), null);
});

test('a sequencer keeps only the latest answer', () => {
  const s = sequencer();
  const a = s.next();
  const b = s.next();
  assert.equal(s.latest(a), false);
  assert.equal(s.latest(b), true);
});

// ---- History, recordings, replay -------------------------------------------------------

const hist = samples.telemetry_history as TelemetryHistory;

function more(h: TelemetryHistory, t: number[], speed: number[]): TelemetryHistory {
  const nulls = t.map(() => null);
  return {
    ...h,
    reset: false,
    t_ms: t,
    series: { speed, g: nulls, hydrogen_fuel: nulls, quantum_fuel: nulls, hull: nulls, shield: nulls, health: nulls, oxygen: nulls, heart_rate: nulls, body_temperature: nulls, boost: nulls, vsi: nulls },
  };
}

test('the Rust history sample has every graphed series, one value per time', () => {
  assert.equal(hist.interval_ms, 1000);
  assert.equal(hist.capacity, 600);
  for (const s of SERIES) assert.equal(hist.series[s.key].length, hist.t_ms.length, s.key);
});

test('history answers merge: new samples appended, a reset or another epoch replaces, the ring stays bounded', () => {
  const last = hist.t_ms.at(-1)!;
  const m = mergeHistory(hist, more(hist, [last + 1000, last + 2000], [1, 2]));
  assert.equal(m.t_ms.length, hist.t_ms.length + 2);
  assert.deepEqual(m.series.speed.slice(-2), [1, 2]);
  assert.equal(m.series.health.length, m.t_ms.length);
  for (const k of ['heart_rate', 'body_temperature', 'boost', 'vsi'] as const) assert.equal(m.series[k].length, m.t_ms.length, k);
  // An overlapping answer adds only what is newer.
  const again = mergeHistory(m, more(hist, [last + 2000, last + 3000], [2, 3]));
  assert.deepEqual(again.series.speed.slice(-3), [1, 2, 3]);
  // Nothing new keeps the same object (no redraw).
  assert.equal(mergeHistory(m, more(hist, [], [])), m);
  const reset = { ...more(hist, [5], [9]), reset: true };
  assert.deepEqual(mergeHistory(m, reset).t_ms, [5]);
  assert.deepEqual(mergeHistory(m, { ...more(hist, [last + 9000], [9]), epoch: hist.epoch + 1 }).t_ms, [last + 9000]);
  const small = { ...hist, capacity: 3 };
  const cut = mergeHistory(small, { ...more(small, [last + 1000, last + 2000], [1, 2]) });
  assert.equal(cut.t_ms.length, 3);
  assert.deepEqual(cut.t_ms, [hist.t_ms.at(-1), last + 1000, last + 2000]);
  // The input is never changed.
  assert.equal(hist.t_ms.length, 3);
});

test('graphs: a fixed or fitted range, paths broken at gaps and missing values', () => {
  assert.deepEqual(seriesRange([0.2, 0.5], { min: 0, max: 1 }), { min: 0, max: 1 });
  const r = seriesRange([10, 20], { min: null, max: null });
  assert.ok(r.min < 10 && r.max > 20);
  const flat = seriesRange([5, 5], { min: null, max: null });
  assert.ok(flat.max > flat.min);
  assert.deepEqual(seriesRange([null], { min: 0, max: null }), { min: 0, max: 1.08 });
  const o = { w: 100, h: 10, end: 10_000, span: 10_000, min: 0, max: 1, gapMs: 3000 };
  assert.equal(sparkPath([0, 1000, 2000], [0, 1, 0.5], o), 'M0 10L10 0L20 5');
  // A missing value and a 5 s gap each start a new run; values outside the range are clamped.
  assert.equal(sparkPath([0, 1000, 2000, 3000, 8000], [0, null, 1, 2, 0], o), 'M0 10M20 0L30 0M80 10');
  // Before the window: left out.
  assert.equal(sparkPath([-5000, 5000], [1, 1], o), 'M50 0');
  assert.equal(sparkPath([], [], o), '');
  assert.equal(latestValue([1, 2, null]), 2);
  assert.equal(latestValue([null]), null);
  assert.deepEqual(windowStats([0, 1, 2], [5, 1, 3], 1), { min: 1, max: 3 });
  assert.equal(windowStats([0], [null], 0), null);
  const speed = SERIES.find((s) => s.key === 'speed')!;
  assert.equal(speed.text(1234.4), '1,234 m/s');
  assert.equal(SERIES.find((s) => s.key === 'health')!.text(81.6), '82%');
  assert.equal(SERIES.find((s) => s.key === 'hull')!.text(0.5), '50%');
});

test('recordings read as time, channel and length', () => {
  const recs = samples.telemetry_recordings as TelemetryRecordings;
  assert.equal(recs.items.length, 2);
  assert.equal(recs.max_files, 20);
  assert.equal(clockText(95_000), '1:35');
  assert.equal(clockText(3_725_000), '1:02:05');
  assert.equal(clockText(null), '—');
  assert.match(recordingText(recs.items[0]!, 'en-US'), /PTU · 4:00$/);
  assert.equal(recordingText({ ...recs.items[0]!, started_ms: null, duration_ms: null }), `${recs.items[0]!.name} · PTU`);
  // The TS stamp matches the Rust one (the seeded names).
  assert.equal(`${stamp(recs.items[0]!.started_ms!)}-PTU.jsonl`, recs.items[0]!.name);
});

test('the TS mock: a replay needs Live telemetry on, as on the Rust side', async () => {
  const { h } = mock();
  const recs = (await h.telemetry_recordings({})) as TelemetryRecordings;
  await assert.rejects(async () => h.telemetry_replay_start({ req: { name: recs.items[0]!.name } }), (e: Fail) => e.code === 'invalid');
  await h.telemetry_configure({ req: { target: ptu, settings: on(false), replace_other: false } });
  const st = await h.telemetry_replay_start({ req: { name: recs.items[0]!.name } });
  assert.equal(st.replay?.name, recs.items[0]!.name);
});

test('Shard history is off by default and its own switch', () => {
  const s = (samples.telemetry_status as TelemetryStatus).settings;
  assert.equal(s.sessions, false);
});

test('only the newest request counts: a slow read after a Clear is dropped', () => {
  const l = new Latest();
  const load = l.next();
  const clear = l.next();
  assert.equal(l.current(load), false, 'the read started before the Clear');
  assert.equal(l.current(clear), true);
});

test('the join history is read again once per revision, at most once a second', () => {
  // The screen's read is on its way or held: a panel mounting adds none.
  assert.deepEqual(sessionsReload(null, null, true, 0, 1000), { at: 'skip' });
  assert.deepEqual(sessionsReload(null, 3, false, 0, 1000), { at: 'skip' });
  assert.deepEqual(sessionsReload(null, null, false, 5000, 1000), { at: 'now' });
  // Already that revision.
  assert.deepEqual(sessionsReload(4, 4, false, 5000, 1000), { at: 'skip' });
  // A backfill moving it again and again: once a second.
  assert.deepEqual(sessionsReload(5, 4, false, 5000, 1000), { at: 'now' });
  assert.deepEqual(sessionsReload(6, 5, false, 300, 1000), { at: 'later', waitMs: 700 });
});

test('the TS mock: Record sessions is its own switch, and a recording replays with pause, seek and speed', async () => {
  const { h, events, tick } = mock();
  await h.telemetry_configure({ req: { target: ptu, settings: on(true), replace_other: false } });
  let st = (await h.telemetry_status({})) as TelemetryStatus;
  assert.equal(st.settings.record, false, 'Metrics + actions never turns it on');
  st = await h.telemetry_record({ req: { on: true } });
  assert.equal(st.settings.record, true);
  // A configure keeps it.
  const c = await h.telemetry_configure({ req: { target: ptu, settings: on(false), replace_other: false } });
  assert.equal(c.status.settings.record, true);
  await h.telemetry_start({ req: ptu });
  tick(3);
  st = (await h.telemetry_status({})) as TelemetryStatus;
  assert.ok(st.recording?.endsWith('-PTU.jsonl'), String(st.recording));
  let recs = (await h.telemetry_recordings({})) as TelemetryRecordings;
  assert.equal(recs.items.length, 3);
  assert.equal(recs.items[0]!.name, st.recording);
  await assert.rejects(async () => h.telemetry_recording_delete({ req: { name: st.recording! } }), (e: Fail) => e.code === 'busy');
  // The history fills from the frames.
  const hh = (await h.telemetry_history({ req: { epoch: null, since_ms: null } })) as TelemetryHistory;
  assert.ok(hh.reset && hh.t_ms.length >= 1);
  // Replay a seeded recording: no channel, the replay in the status and on its events.
  const seeded = recs.items[1]!;
  st = await h.telemetry_replay_start({ req: { name: seeded.name } });
  assert.equal(st.streaming, null);
  assert.equal(st.recording, null);
  assert.equal(st.replay?.name, seeded.name);
  const first = events.at(-1)!;
  assert.equal(first.frame?.received_ms, seeded.started_ms);
  assert.equal(first.replay?.position_ms, 0);
  tick(2);
  assert.equal(events.at(-1)!.replay!.position_ms, 200);
  st = await h.telemetry_replay_control({ req: { playing: false, seek_ms: 60_000, speed: 99 } });
  assert.equal(st.replay?.playing, false);
  assert.equal(st.replay?.speed, 16);
  assert.equal(st.replay?.position_ms, 60_000);
  const seekEv = events.filter((e) => e.frame).at(-1)!;
  assert.equal(seekEv.frame!.received_ms, seeded.started_ms! + 60_000);
  const after = (await h.telemetry_history({ req: { epoch: null, since_ms: null } })) as TelemetryHistory;
  assert.equal(after.t_ms.length, 61, 'the minute that led there, and the frame');
  tick(5);
  assert.equal((await h.telemetry_status({})).replay?.position_ms, 60_000, 'paused');
  // A paused replay's frame is still what it shows: the control states do not go NO DATA.
  let cs = await h.telemetry_control_states({});
  assert.ok(!cs.stale && cs.frame_age_s === 0, 'paused replay: not stale');
  await h.telemetry_replay_control({ req: { playing: true, seek_ms: null, speed: null } });
  tick(200);
  st = (await h.telemetry_status({})) as TelemetryStatus;
  assert.equal(st.replay?.ended, true);
  assert.equal(st.replay?.position_ms, seeded.duration_ms);
  cs = await h.telemetry_control_states({});
  assert.ok(!cs.stale, 'ended replay: not stale');
  await assert.rejects(async () => h.telemetry_recording_delete({ req: { name: seeded.name } }), (e: Fail) => e.code === 'busy');
  await h.telemetry_stop({});
  await assert.rejects(async () => h.telemetry_replay_control({ req: { playing: true, seek_ms: null, speed: null } }), (e: Fail) => e.code === 'invalid');
  recs = await h.telemetry_recording_delete({ req: { name: seeded.name } });
  assert.equal(recs.items.length, 2);
});

const gamelog = samples.telemetry_gamelog as GameLogView;

test('Game.log events: newest first, tones, labels, where and the people groups', () => {
  const ev = recentEvents(gamelog);
  assert.equal(ev.length, gamelog.events.length);
  assert.ok(ev[0]!.seq > ev.at(-1)!.seq, 'newest first');
  assert.equal(recentEvents(gamelog, 3).length, 3);
  assert.deepEqual(recentEvents(null), []);
  assert.equal(eventTone('session_dropped'), 'destructive');
  assert.equal(eventTone('spawned'), 'muted');
  assert.equal(eventLabel('respawned'), 'Respawn');
  assert.equal(clock(Date.UTC(2026, 10, 23, 14, 3, 27), 'UTC'), '14:03:27');
  assert.equal(clock(null), '—');
  assert.match(whereText(gamelog), /^Stanton · Mock Planet One · near Mock Port \(ATC, from Game\.log\) · /);
  // Without the ATC hint the line is as before; the hint is labelled as from the log.
  const noAtc = structuredClone(gamelog);
  noAtc.signals.atc = null;
  assert.doesNotMatch(whereText(noAtc), /ATC/);
  assert.equal(eventLabel('refinery_done'), 'Refinery');
  assert.equal(eventTone('refinery_done'), 'success');
  const refinery = gamelog.events.find((e) => e.kind === 'refinery_done');
  assert.equal(refinery?.detail, 'Refinery work order ready at Mock Refinery Station');
  assert.deepEqual(refinery?.data, { type: 'refinery_done', count: 1, station: 'Mock Refinery Station' });
  const g = groupPeople(gamelog.people!.people);
  assert.deepEqual(
    g.map((x) => x.relation),
    ['crew', 'party', 'party_likely', 'nearby'],
  );
  assert.equal(g[0]!.people[0]!.name, 'TestPilot_Lead');
  assert.deepEqual(groupPeople(null), []);
  // Samples carry synthetic handles only.
  for (const p of gamelog.people!.people) assert.match(p.name, /^TestPilot_/);
  // Events never carry a handle.
  assert.ok(!JSON.stringify(gamelog.events).includes('TestPilot'));
});

test('the TS mock sends Game.log only with its switch, and people only with theirs', async () => {
  const { h, events, tick } = mock();
  await h.telemetry_configure({ req: { target: ptu, settings: on(false), replace_other: false } });
  await h.telemetry_start({ req: ptu });
  tick(3);
  assert.ok(events.every((e) => e.gamelog === null), 'off by default');
  assert.equal(await h.telemetry_gamelog({}), null);
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true), replace_other: false } });
  const g = events.findLast((e) => e.gamelog)?.gamelog;
  assert.ok(g);
  assert.equal(g.people, null);
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true, true), replace_other: false } });
  assert.equal(events.findLast((e) => e.gamelog)?.gamelog?.people?.counts.total, gamelog.people!.counts.total);
  const cleared = await h.telemetry_people_clear({});
  assert.equal(cleared?.people?.people.length, 0);
  await h.telemetry_stop({});
  assert.equal(await h.telemetry_gamelog({}), null);
  assert.equal(await h.telemetry_people_clear({}), null);
});

test('the TS mock answers missions only with Game.log events and their own switch', async () => {
  const { h } = mock();
  const view = samples.telemetry_missions as MissionsView;
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true), replace_other: false } });
  await h.telemetry_start({ req: ptu });
  assert.equal(await h.telemetry_missions({}), null, 'off by default');
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true, false, false, true), replace_other: false } });
  const v = await h.telemetry_missions({});
  assert.ok(v);
  assert.equal(v.active.length, view.active.length);
  assert.ok(v.recent.some((r) => r.shared));
  // No time limit in game data yet: no expiry, and it says so.
  assert.ok(v.active.every((a) => a.expires_ms === null && a.expires_basis === 'none'));
  // Keys only: no mission id, no handle.
  assert.ok(v.active.every((a) => /^[0-9a-f]{12}$/.test(a.key)));
  assert.ok(!JSON.stringify(v).includes('TestPilot') && !JSON.stringify(v).includes('-4000-8000-'));
  // Missions ride on Game.log events.
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, false, false, false, true), replace_other: false } });
  assert.equal(await h.telemetry_missions({}), null);
  await h.telemetry_stop({});
  assert.equal(await h.telemetry_missions({}), null);
});

test('the TS mock keeps the finished runs once each and a Clear holds', async () => {
  const { h } = mock();
  const empty = await h.telemetry_mission_history({});
  assert.deepEqual(empty.items, []);
  assert.equal(empty.path, null);
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true, false, false, true), replace_other: false } });
  await h.telemetry_start({ req: ptu });
  const full = await h.telemetry_mission_history({});
  const view = samples.telemetry_missions as MissionsView;
  assert.equal(full.items.length, view.recent.length);
  assert.ok(full.items.every((r, i) => i === 0 || (r.ended_ms ?? 0) <= (full.items[i - 1].ended_ms ?? 0)), 'newest end first');
  assert.equal((await h.telemetry_mission_history({})).revision, full.revision, 'read again: nothing new');
  const json = JSON.stringify(full);
  assert.ok(!json.includes('TestPilot') && !json.includes('-4000-8000-') && !json.includes('giver'));
  const cleared = await h.telemetry_mission_history_clear({});
  assert.deepEqual(cleared.items, []);
  assert.ok(cleared.cleared_ms !== null && cleared.revision > full.revision);
  // The running view and a later read bring none of them back.
  assert.deepEqual((await h.telemetry_missions({}))!.recent, []);
  assert.deepEqual((await h.telemetry_mission_history({})).items, []);
  // The samples' shape.
  const s = samples.telemetry_mission_history as TelemetryMissionHistory;
  assert.equal(s.items.length, view.recent.length);
  assert.equal((samples.telemetry_mission_history_clear as TelemetryMissionHistory).items.length, 0);
});

test('the TS mock answers mission cooldowns with missions on, and a Clear empties them', async () => {
  const view = samples.telemetry_missions as MissionsView;
  const own = view.recent.find((r) => !r.shared && r.ended_ms !== null)!;
  // Synthetic, in the Rust view's shape (the samples carry it once regenerated).
  const cooldowns: MissionCooldowns = {
    items: [{ key: own.key, contract: own.contract ?? 'Mock', title: own.title ?? 'Mock', last_end_ms: own.ended_ms!, result: own.result, earliest_ms: own.ended_ms! + 12 * 60_000, latest_ms: own.ended_ms! + 18 * 60_000, basis: 'gamedata' }],
    gamedata_timers: 2,
    config_timers: 2,
    observed_min_samples: 3,
    farm: { session: null, rows: [], quiet: false },
  };
  const { h } = mock({ missionCooldowns: cooldowns });
  assert.equal(await h.telemetry_mission_cooldowns({}), null, 'no reader');
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true), replace_other: false } });
  await h.telemetry_start({ req: ptu });
  assert.equal(await h.telemetry_mission_cooldowns({}), null, 'Missions off');
  await h.telemetry_configure({ req: { target: ptu, settings: on(false, true, false, false, true), replace_other: false } });
  const v = await h.telemetry_mission_cooldowns({});
  assert.ok(v);
  assert.deepEqual(v.items.map((c) => [c.key, c.basis]), [[own.key, 'gamedata']]);
  assert.ok(!JSON.stringify(v).includes('-4000-8000-'));
  await h.telemetry_mission_history_clear({});
  assert.deepEqual((await h.telemetry_mission_cooldowns({}))!.items, []);
  await h.telemetry_stop({});
  assert.equal(await h.telemetry_mission_cooldowns({}), null);
});

const sessions = samples.telemetry_sessions as TelemetrySessions;

test('the session history: newest first, same-shard and dropped marks, filters, durations', () => {
  assert.equal(sessions.items.length, 4);
  assert.equal(sessions.path, null, 'memory only on the mock');
  const rows = sessionRows(sessions.items);
  assert.equal(rows.length, 4);
  // The PTU rejoin of mock_use1b_0_001 after the drop is "the same shard as before".
  const rejoin = rows.find((r) => r.stint.left_reason === 'shard_change')!;
  assert.equal(rejoin.sameShard, true);
  assert.equal(rows.find((r) => r.stint.dropped)!.sameShard, false);
  assert.equal(rows.filter((r) => r.sameShard).length, 1);
  // A filter keeps the marks of the whole list.
  const ptu = sessionRows(sessions.items, 'PTU');
  assert.equal(ptu.length, 3);
  assert.equal(ptu.filter((r) => r.sameShard).length, 1);
  assert.equal(sessionRows(sessions.items, 'all', 'EU West').length, 1);
  assert.deepEqual(sessionFilters(sessions.items), { channels: ['LIVE', 'PTU'], regions: ['EU West', 'US East'] });
  assert.equal(regionOf({ region: null, region_code: 'apse2' }), 'APSE2');
  assert.equal(durationText(3725), '1h 02m');
  assert.equal(durationText(754), '12m 34s');
  assert.equal(durationText(45.9), '45s');
  assert.equal(durationText(null), '—');
  assert.equal(LEFT_REASON.dropped.tone, 'destructive');
  assert.deepEqual(sessionRows(null), []);
  // Nothing private in a row.
  const j = JSON.stringify(sessions);
  for (const bad of ['203.0.113', 'address', 'port', 'TestPilot']) assert.ok(!j.includes(bad), bad);
});

test('the TS mock lists and clears the session history', async () => {
  const { h } = mock();
  const v = await h.telemetry_sessions({});
  assert.equal(v.items.length, sessions.items.length);
  const c = await h.telemetry_sessions_clear({});
  assert.equal(c.items.length, 0);
  assert.ok(c.revision > v.revision);
  assert.equal((await h.telemetry_sessions({})).items.length, 0);
});

test('the privacy lines say where the data comes from, and the docs say the same', () => {
  assert.equal(TELEMETRY_LOCAL, "Live data comes from your own game on this PC, through the game's local telemetry API new in 5.0. Nothing leaves this PC.");
  assert.equal(GAMELOG_LOCAL, "Read from the game's own log file on this PC. Nothing leaves this PC.");
  const flat = (f: string) => readFileSync(new URL(`../../docs/${f}`, import.meta.url), 'utf8').replace(/\s+/g, ' ');
  for (const doc of ['privacy.md', 'user-guide.md']) {
    assert.ok(flat(doc).includes(TELEMETRY_LOCAL), doc);
    assert.ok(flat(doc).includes(GAMELOG_LOCAL), doc);
  }
});

// ---- Page layout helpers (the cockpit hero, the warning band, the "Not active" list) ----------

const LINKS: LinkStatus[] = [
  { state: 'disabled' },
  { state: 'connecting' },
  { state: 'connected' },
  { state: 'game_not_running' },
  { state: 'unreachable', reason: 'Port closed' },
  { state: 'no_schema', reason: 'Unknown build' },
];
const BY_LINK: Record<LinkStatus['state'], PagePhase> = {
  disabled: 'stopped',
  connecting: 'connecting',
  connected: 'no_frames',
  game_not_running: 'waiting',
  passphrase_refused: 'refused',
  no_passphrase_yet: 'no_passphrase',
  unreachable: 'unreachable',
  no_schema: 'no_schema',
};

test('pagePhase: a live frame first, then replay, then a first start, then the link', () => {
  for (const link of LINKS) {
    for (const running of [false, true]) {
      for (const starting of [false, true]) {
        for (const replay of [false, true]) {
          for (const hasFrame of [false, true]) {
            for (const inShip of [false, true]) {
              const got = pagePhase({ link, running, starting, replay, hasFrame, inShip });
              const live = hasFrame && (replay || link.state === 'connected');
              const want: PagePhase = live ? (inShip ? 'in_ship' : 'on_foot') : replay ? 'replay_loading' : starting && !running ? 'starting' : BY_LINK[link.state];
              assert.equal(got, want, JSON.stringify({ link, running, starting, replay, hasFrame, inShip }));
            }
          }
        }
      }
    }
  }
  // The link dropped mid-session: the last frame is stale, the link's hero shows instead.
  const kept = { running: true, starting: false, replay: false, hasFrame: true, inShip: true };
  assert.equal(pagePhase({ ...kept, link: { state: 'game_not_running' } }), 'waiting');
  assert.equal(pagePhase({ ...kept, link: { state: 'unreachable', reason: 'Port closed' } }), 'unreachable');
  assert.equal(pagePhase({ ...kept, link: { state: 'connected' } }), 'in_ship');
  // A replay's frame is shown whatever the link says.
  assert.equal(pagePhase({ ...kept, replay: true, inShip: false, link: { state: 'game_not_running' } }), 'on_foot');
  // inShip alone means nothing without a frame.
  assert.equal(pagePhase({ link: { state: 'connected' }, running: true, starting: false, replay: false, hasFrame: false, inShip: true }), 'no_frames');
});

test('statusHero: title, button and steps per phase and USER.cfg line state', () => {
  const states = (h: ReturnType<typeof statusHero>) => h!.steps.map((s) => s.state).join(',');
  assert.equal(statusHero('on_foot', 'set'), null);
  assert.equal(statusHero('in_ship', null), null);

  const replay = statusHero('replay_loading', 'missing')!;
  assert.equal(replay.title, 'Loading the recording');
  assert.equal(replay.detail, '');
  assert.equal(replay.action, null);
  assert.deepEqual(replay.steps, []);

  const starting = statusHero('starting', 'set')!;
  assert.equal(starting.title, "Reading the game's schema");
  assert.equal(starting.action, null);
  assert.equal(states(starting), 'done,todo,todo');

  const stopped = statusHero('stopped', 'set')!;
  assert.equal(stopped.title, 'Stopped');
  assert.equal(stopped.detail, 'Not reading the game.');
  assert.equal(stopped.action, 'start');

  const waiting = statusHero('waiting', 'set')!;
  assert.equal(waiting.title, 'Waiting for the game');
  assert.equal(waiting.action, null);
  assert.equal(states(waiting), 'done,now,todo');
  assert.deepEqual(waiting.steps.map((s) => s.id), ['line', 'game', 'spawn']);

  for (const line of ['missing', 'no-file', 'other'] as CvarState[]) {
    const h = statusHero('waiting', line)!;
    assert.equal(h.title, 'One line is missing in USER.cfg', line);
    assert.equal(h.action, 'settings', line);
    assert.equal(h.tone, 'warning', line);
    assert.equal(h.steps[0]!.state, 'problem', line);
    assert.equal(h.steps[0]!.text, 'missing', line);
    assert.equal(states(h), 'problem,todo,todo', line);
  }

  const unknown = statusHero('waiting', null)!;
  assert.equal(unknown.title, 'Waiting for the game');
  assert.equal(unknown.steps[0]!.state, 'todo');

  const connecting = statusHero('connecting', 'set')!;
  assert.equal(connecting.title, 'Looking for the game');
  assert.equal(states(connecting), 'done,now,todo');

  const unreachable = statusHero('unreachable', 'set', 'Port closed')!;
  assert.equal(unreachable.title, 'Cannot reach the game');
  assert.equal(unreachable.detail, 'Port closed. Retrying.');
  assert.equal(unreachable.action, null);

  const noSchema = statusHero('no_schema', 'set', 'Unknown build')!;
  assert.equal(noSchema.title, 'Cannot read this build');
  assert.equal(noSchema.detail, 'Unknown build');
  assert.equal(noSchema.action, 'start');
  assert.equal(noSchema.tone, 'destructive');

  const connected = statusHero('no_frames', 'set')!;
  assert.equal(connected.title, 'Connected');
  assert.equal(connected.detail, 'Frames start once you have spawned.');
  assert.equal(connected.action, null);
  assert.equal(states(connected), 'done,done,now');
  // A mock backend with the line "missing" still reads: connected proves the line works.
  for (const line of ['missing', 'no-file', 'other', null] as (CvarState | null)[]) assert.equal(states(statusHero('no_frames', line)), 'done,done,now', String(line));
  // Only the waiting phase sends to Settings.
  for (const p of ['starting', 'stopped', 'connecting', 'unreachable', 'no_schema', 'no_frames'] as PagePhase[]) assert.notEqual(statusHero(p, 'missing')!.action, 'settings', p);
});

test('sortWarnings puts destructive first and keeps the order otherwise', () => {
  const list: Annunciator[] = [
    { id: 'fuel', label: 'Hydrogen low', tone: 'warning' },
    { id: 'health', label: 'Health low', tone: 'destructive' },
    { id: 'g', label: 'High G', tone: 'warning' },
    { id: 'hull', label: 'Hull critical', tone: 'destructive' },
  ];
  assert.deepEqual(sortWarnings(list).map((a) => a.id), ['health', 'hull', 'fuel', 'g']);
  assert.deepEqual(list.map((a) => a.id), ['fuel', 'health', 'g', 'hull'], 'input untouched');
  assert.deepEqual(sortWarnings([]), []);
});

test('isLow: below the threshold only, never without a value', () => {
  assert.equal(isLow(0.29, 0.3), true);
  assert.equal(isLow(0.3, 0.3), false);
  assert.equal(isLow(0.31, 0.3), false);
  assert.equal(isLow(null, 0.3), false);
  assert.equal(isLow(undefined, 0.3), false);
  assert.equal(isLow(0, 0.1), true);
});

test('shipLabel drops the trailing entity id only', () => {
  assert.equal(shipLabel('ANVL_Arrow_9876543210'), 'ANVL_Arrow');
  assert.equal(shipLabel('AEGS_Gladius_123456'), 'AEGS_Gladius');
  assert.equal(shipLabel('MISC_Hull_C_12345'), 'MISC_Hull_C_12345');
  assert.equal(shipLabel('Drake Cutlass Black'), 'Drake Cutlass Black');
  assert.equal(shipLabel('_1234567'), '_1234567');
  assert.equal(shipLabel(null), null);
});

test('sectionPlan: every section is a card or a row, in screen order', () => {
  const off = { alertsOn: false, alertCount: 0, connected: false, replay: false, hasFrame: false, historySamples: 0, gamelogOn: false, missionsOn: false, recordOn: false, recordingCount: 0, recordingNow: false, recordError: false };
  const all = ['alerts', 'actions', 'history', 'gamelog', 'missions', 'recordings', 'raw'];
  const check = (p: ReturnType<typeof sectionPlan>) => {
    const ids = [...p.cards, ...p.rows.map((r) => r.id)];
    assert.deepEqual([...ids].sort(), [...all].sort());
    assert.deepEqual(p.cards, all.filter((id) => p.cards.includes(id as never)));
    assert.deepEqual(p.rows.map((r) => r.id), all.filter((id) => !p.cards.includes(id as never)));
  };

  // Game off, every switch off: seven rows, no cards.
  const cold = sectionPlan(off);
  check(cold);
  assert.deepEqual(cold.cards, []);
  assert.equal(cold.rows.length, 7);
  assert.deepEqual(cold.rows.map((r) => [r.id, r.settings]), [['alerts', true], ['actions', false], ['history', false], ['gamelog', true], ['missions', true], ['recordings', true], ['raw', false]]);
  assert.equal(cold.rows[0]!.text, 'Notifications are off.');
  assert.equal(cold.rows[3]!.label, 'Game.log events');

  // Saved recordings with the game off: recordings is a card.
  const saved = sectionPlan({ ...off, recordingCount: 2 });
  check(saved);
  assert.deepEqual(saved.cards, ['recordings']);

  // Connected, no frame yet: actions is a card; history waits.
  const connected = sectionPlan({ ...off, connected: true, alertsOn: true });
  check(connected);
  assert.deepEqual(connected.cards, ['alerts', 'actions']);

  // Flying with everything on.
  const flying = sectionPlan({ ...off, alertsOn: true, connected: true, hasFrame: true, historySamples: 40, gamelogOn: true, missionsOn: true, recordOn: true, recordingNow: true });
  check(flying);
  assert.deepEqual(flying.cards, all);
  assert.deepEqual(flying.rows, []);

  // Replay before its first frame: recordings and actions are cards.
  const replay = sectionPlan({ ...off, replay: true });
  check(replay);
  assert.deepEqual(replay.cards, ['actions', 'recordings']);

  // Old alerts listed with notifications off, kept history, a record error.
  const leftovers = sectionPlan({ ...off, alertCount: 1, historySamples: 3, recordError: true });
  check(leftovers);
  assert.deepEqual(leftovers.cards, ['alerts', 'history', 'recordings']);

  // Missions rides on Game.log events: its switch alone stays a row.
  const missionsAlone = sectionPlan({ ...off, missionsOn: true });
  check(missionsAlone);
  assert.ok(!missionsAlone.cards.includes('missions'));
  const both = sectionPlan({ ...off, gamelogOn: true, missionsOn: true });
  assert.deepEqual(both.cards, ['gamelog', 'missions']);
});

test('contextWord: one short word for the strip, only while connected', () => {
  const c = { mode: 'pilot' as const, vehicle_type: 'ship', ship: 'TEST_Ship', master: 'scm', since: 100 };
  assert.deepEqual(contextWord(c, true), { word: 'Pilot', hint: 'Pilot: TEST_Ship, SCM' });
  assert.equal(contextWord(c, false), null);
  assert.equal(contextWord(null, true), null);
  assert.deepEqual(contextWord({ mode: 'onfoot', vehicle_type: null, ship: null, master: null, since: null }, true), { word: 'On foot', hint: 'On foot' });
  assert.equal(contextWord({ ...c, mode: 'eva', ship: null, master: null }, true)?.word, 'EVA');
});

test('the TS mock: a release is the last window out (one mock, one window) and stops the stream', async () => {
  const { h } = mock();
  await h.telemetry_configure({ req: { target: ptu, settings: on(false), replace_other: false } });
  const st = await h.telemetry_start({ req: ptu });
  assert.deepEqual(st.streaming, ptu);
  const r = await h.telemetry_release({});
  assert.equal(r.streaming, null);
});

test('the Live screen releases the stream on close and the store follows the other window', () => {
  const screen = readFileSync(new URL('../src/components/screens/TelemetryScreen.svelte', import.meta.url), 'utf8');
  assert.match(screen, /onDestroy\(\(\) => void telemetry\.release\(\)\)/);
  assert.doesNotMatch(screen, /onDestroy\(\(\) => void telemetry\.stop\(\)\)/);
  const store = readFileSync(new URL('../src/lib/stores/telemetry.svelte.ts', import.meta.url), 'utf8');
  // (`pc`: a paired device's periodic read, quiet.)
  assert.match(store, /onTelemetryStatus\(\(e\) => \{[^}]*if \(e\.from !== me\) void this\.load\(e\.from === 'pc'\);/);
  // The display window takes alerts quiet: no toast or list, a sound only when it is the one that plays.
  assert.match(store, /if \(e\.alerts\?\.length\) telemetryAlerts\.take\(e\.alerts, this\.quietAlerts\)/);
});
