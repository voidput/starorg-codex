/**
 * What the Logbook part lists (`logbook`; docs/telemetry-designer.md): the steps of the contract the
 * game follows, the open contracts, the cooldowns, the sessions kept and the totals. `of` picks one.
 * They come from the app's own commands (`telemetry_missions`, `telemetry_mission_cooldowns`,
 * `telemetry_mission_history`, `telemetry_sessions`, `telemetry_usage`), not from signals: titles and
 * history stay in the windows of the PC, whose stores offer the part its host
 * (lib/stores/logbook.svelte.ts). A paired device, a stream and the game overlay have none.
 *
 * `logbookOf` takes only the fields listed below: no money, no giver, no server reaches a panel.
 * What nothing says is said in words or left out, never 0: the log names neither the steps to come
 * nor their order, and deaths and ships lost are counted for the running session only.
 * Pure; tests/designerlogbook.test.ts.
 */
import type { MissionCooldowns, MissionStep, MissionsView, MissionRun, TelemetryStint, TelemetryUsageTotals } from '../contract/telemetry.ts';
import { missionStats, readyStage } from '../missions.ts';
import { durationText } from '../telemetry.ts';
import { clockLeft } from '../timers.ts';
import { connections } from '../usage.ts';
import { MIN_WORD_PX, textWidth } from './fit.ts';
import { MAX_LOG_ROWS, type LogList, type Tone } from './panel.ts';

// ---- What is read ---------------------------------------------------------------------------

export interface LogContract {
  title: string;
  shared: boolean;
  /** Null: the game follows one and does not say which. */
  followed: boolean | null;
  objective: string | null;
  done: number | null;
  total: number | null;
  /** When it ends (Unix ms), where the game says it: the followed one only. */
  ends: number | null;
  steps: readonly MissionStep[];
}
export interface LogCooldown {
  title: string;
  earliest: number | null;
  latest: number | null;
}
export interface Logbook {
  /** Null: missions are not read now. */
  contracts: LogContract[] | null;
  /** When the game that runs (or ran last) was started. */
  started: number | null;
  cooldowns: LogCooldown[] | null;
  /** Null: not read. */
  stints: readonly TelemetryStint[] | null;
  runs: readonly MissionRun[] | null;
  usage: TelemetryUsageTotals | null;
  /** The setting that is off and has to be on, by the name it has in Settings. */
  off: { missions: string | null; sessions: string | null };
}
const list = <T>(v: readonly T[] | null | undefined): readonly T[] => (Array.isArray(v) ? v : []);

/** Only what the part shows, out of the app's answers. */
export function logbookOf(o: {
  missions: Pick<MissionsView, 'active' | 'session'> | null;
  cooldowns: Pick<MissionCooldowns, 'items'> | null;
  stints: readonly TelemetryStint[] | null;
  runs: readonly MissionRun[] | null;
  usage: TelemetryUsageTotals | null;
  settings: { gamelog: boolean; missions: boolean; sessions: boolean } | null;
}): Logbook {
  const s = o.settings;
  const need = (on: boolean | undefined, name: string) => (s && !s.gamelog ? 'Read Game.log events' : s && !on ? name : null);
  return {
    contracts: o.missions
      ? list(o.missions.active).map((m) => ({ title: m.title, shared: m.shared, followed: m.tracked, objective: m.objective, done: m.objectives_done, total: m.objectives_total, ends: m.expires_ms, steps: list(m.steps) }))
      : null,
    started: o.missions?.session?.game_start_ms ?? null,
    cooldowns: o.cooldowns ? list(o.cooldowns.items).map((c) => ({ title: c.title, earliest: c.earliest_ms, latest: c.latest_ms })) : null,
    stints: o.stints,
    runs: o.runs,
    usage: o.usage,
    off: { missions: need(s?.missions, 'Missions'), sessions: need(s?.sessions, 'Shard history') },
  };
}

// ---- What is drawn --------------------------------------------------------------------------

/** The sign before a row; its word is in the row, so colour is never the only one. */
export type LogMark = 'done' | 'now' | 'open' | 'failed' | 'gone';
export interface LogRow {
  mark: LogMark | null;
  name: string;
  /** The columns after the name; null: nothing known, drawn as a dash. */
  cells: (string | null)[];
  tone?: Tone;
  /** Which rows stay when they do not all fit: the smallest first. */
  keep: number;
}
export type LogView =
  | { t: 'words'; text: string }
  | {
      t: 'list';
      /** The contract, or since when: over the rows. */
      title: string | null;
      /** At the end of that line: "2 of 5 done". */
      sum: string | null;
      /** The columns' names; none for a list whose cells say it themselves. */
      head: string[] | null;
      rows: LogRow[];
    };

export const NO_LOG_HOST = 'On the PC only';
export const LOG_READING = 'Reading';
const words = (text: string): LogView => ({ t: 'words', text });
const turnOn = (name: string): LogView => words(`Turn on "${name}" in Settings > Add-ons > Live telemetry`);
export const NO_READER = 'Game.log is not read now';

/** The words of a step's state. `named`: the game named it and logged no more of it, so it is neither to do for certain nor done. */
export const STEP_WORD: Readonly<Record<MissionStep['state'], { word: string; mark: LogMark; tone?: Tone; keep: number }>> = {
  now: { word: 'Now', mark: 'now', keep: 0 },
  named: { word: 'Open', mark: 'open', keep: 1 },
  failed: { word: 'Failed', mark: 'failed', tone: 'danger', keep: 1 },
  done: { word: 'Done', mark: 'done', tone: 'dim', keep: 2 },
  withdrawn: { word: 'Withdrawn', mark: 'gone', tone: 'dim', keep: 3 },
};
const KIND_WORD = { pickup: 'Pick up', dropoff: 'Drop off' } as const;

/** "Deliver 0/8 SCU" is the text of the moment the step was named: its 0 is no count. */
export const stepText = (t: string): string => t.replace(/\b0\/(?=\d)/g, '').replace(/\s*:\s*$/, '').trim();
/** The same step whatever its count says. */
const same = (a: string, b: string): boolean => {
  const n = (t: string) => t.replace(/\d+\/(?=\d)/g, '').replace(/\s*:\s*$/, '').trim().toLowerCase();
  return n(a) === n(b);
};

function stepsOf(log: Logbook, names: boolean): LogView {
  const all = log.contracts ?? [];
  const c = all.find((x) => x.followed === true);
  if (!c) return words(all.some((x) => x.followed === null) ? 'The game does not say which contract it follows' : 'No contract followed');
  const rows: LogRow[] = c.steps.map((s, i) => {
    const w = STEP_WORD[s.state] ?? STEP_WORD.named;
    const text = names && s.text ? stepText(s.text) : null;
    return { mark: w.mark, name: text ?? `${s.kind ? KIND_WORD[s.kind] : 'Step'} ${i + 1}`, cells: [w.word], tone: w.tone, keep: w.keep };
  });
  // The objective the game shows now: the link's own words, newer than the log's.
  if (c.objective) {
    const at = c.steps.findIndex((s) => s.text !== null && same(s.text, c.objective!));
    if (at < 0) rows.push({ mark: 'now', name: names ? stepText(c.objective) : `Step ${rows.length + 1}`, cells: ['Now'], keep: 0 });
    else if (names) rows[at]!.name = stepText(c.objective);
  }
  if (!rows.length) return words('This contract lists no steps');
  return { t: 'list', title: names ? c.title : 'Contract', sum: c.total !== null && c.total > 0 && c.done !== null ? `${c.done} of ${c.total} done` : null, head: null, rows };
}

function contractsOf(log: Logbook, now: number, names: boolean): LogView {
  const all = log.contracts ?? [];
  if (!all.length) return words('No contract accepted');
  const timed = all.some((c) => c.ends !== null);
  const rows = [...all]
    .sort((a, b) => Number(b.followed === true) - Number(a.followed === true))
    .map((c, i): LogRow => {
      const over = c.ends !== null && c.ends <= now;
      const left = c.ends === null ? null : over ? 'Over' : clockLeft(c.ends - now);
      const steps = c.total !== null && c.total > 0 && c.done !== null ? `${c.done} of ${c.total}` : null;
      return { mark: c.followed === true ? 'now' : null, name: `${names ? c.title : `Contract ${i + 1}`}${c.shared ? ' (shared)' : ''}`, cells: timed ? [left, steps] : [steps], keep: c.followed === true ? 0 : 1 };
    });
  return { t: 'list', title: null, sum: null, head: timed ? ['Contract', 'Time left', 'Steps'] : ['Contract', 'Steps'], rows };
}

const minutes = (ms: number): number => Math.max(1, Math.ceil(ms / 60_000));
const span = (m: number): string => (m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`);
/** When a contract is back: a firm latest time, or an estimate that says so. */
export function cooldownWord(c: Pick<LogCooldown, 'earliest' | 'latest'>, now: number): { word: string; mark: LogMark; tone?: Tone } {
  const stage = readyStage(c.earliest, c.latest, now);
  if (stage === 'up' || (c.latest !== null && now >= c.latest)) return { word: 'Ready', mark: 'done' };
  if (stage === 'maybe') return { word: 'May be ready', mark: 'now' };
  const to = c.latest === null ? null : minutes(c.latest - now);
  const from = c.earliest === null ? null : minutes(c.earliest - now);
  if (to === null) return from === null ? { word: 'Time not known', mark: 'open', tone: 'dim' } : { word: `About ${span(from)}`, mark: 'open' };
  if (from === null || from >= to) return { word: span(to), mark: 'open' };
  return { word: to < 60 ? `${from} to ${to} min` : `${span(from)} to ${span(to)}`, mark: 'open' };
}
function cooldownsOf(log: Logbook, now: number, names: boolean): LogView {
  const all = log.cooldowns ?? [];
  if (!all.length) return words('No cooldown running');
  // The next one: by its firm time where one is known, else by the estimate, which says so.
  const firm = all.map((c) => c.latest).filter((t): t is number => t !== null && t > now);
  const likely = all.map((c) => c.earliest).filter((t): t is number => t !== null && t > now);
  return {
    t: 'list',
    title: firm.length ? `Next ready in ${clockLeft(Math.min(...firm) - now)}` : likely.length ? `Next ready in about ${span(minutes(Math.min(...likely) - now))}` : null,
    sum: null,
    head: null,
    rows: all.map((c, i) => {
      const w = cooldownWord(c, now);
      return { mark: w.mark, name: names ? c.title : `Contract ${i + 1}`, cells: [w.word], tone: w.tone, keep: 0 };
    }),
  };
}

/** One start of the game: the servers joined from it. */
export interface LogSession {
  from: number;
  /** Null: still on a server. */
  to: number | null;
  play_s: number;
  /** Null: no contract history is kept. */
  contracts: number | null;
  drops: number;
}
/** The sessions kept, newest first: stints of one game start together; one without a start is its own. */
export function sessionsOf(stints: readonly TelemetryStint[] | null, runs: readonly MissionRun[] | null, now: number): LogSession[] {
  const by = new Map<string, TelemetryStint[]>();
  list(stints).forEach((s, i) => {
    const k = s.log_started ? `${s.channel ?? ''} ${s.log_started}` : `#${i}`;
    by.set(k, [...(by.get(k) ?? []), s]);
  });
  const seconds = (s: TelemetryStint): number => (s.left_ms === null ? Math.max(0, now - s.joined_ms) / 1000 : (s.uptime_s ?? Math.max(0, s.left_ms - s.joined_ms) / 1000));
  const out = [...by.values()].map((g): LogSession => {
    const from = Math.min(...g.map((s) => s.joined_ms));
    const open = g.some((s) => s.left_ms === null);
    return { from, to: open ? null : Math.max(...g.map((s) => s.left_ms!)), play_s: g.reduce((n, s) => n + seconds(s), 0), contracts: null, drops: g.filter((s) => s.dropped).length };
  });
  out.sort((a, b) => b.from - a.from);
  if (runs !== null) {
    out.forEach((s) => (s.contracts = 0));
    // A run belongs to the session it ended in: the last one begun before its end.
    for (const r of runs) {
      if (r.result !== 'complete' || r.ended_ms === null) continue;
      const s = out.find((x) => x.from <= r.ended_ms!);
      if (s) s.contracts!++;
    }
  }
  return out;
}
const day = (ms: number, tz?: string): string => new Intl.DateTimeFormat('en-CA', { timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit' }).format(ms);
export function whenText(ms: number, now: number, tz?: string): string {
  const at = new Intl.DateTimeFormat('en-GB', { timeZone: tz, hour: '2-digit', minute: '2-digit', hour12: false }).format(ms);
  if (day(ms, tz) === day(now, tz)) return `Today ${at}`;
  if (day(ms, tz) === day(now - 86_400_000, tz)) return `Yesterday ${at}`;
  return `${dateText(ms, tz)} ${at}`;
}
const dateText = (ms: number, tz?: string): string => new Intl.DateTimeFormat('en-GB', { timeZone: tz, day: 'numeric', month: 'short' }).format(ms);

function sessionList(log: Logbook, now: number, tz?: string): LogView {
  // What this start of the game holds is the Session panel's, not an earlier session.
  const all = sessionsOf(log.stints, log.runs, now).filter((s) => s.to !== null && !(log.started !== null && s.from >= log.started));
  if (!all.length) return words('No earlier session kept yet');
  const counted = log.runs !== null;
  return {
    t: 'list',
    title: null,
    sum: null,
    head: ['Session', 'Played', ...(counted ? ['Contracts'] : []), 'Drops'],
    rows: all.slice(0, MAX_LOG_ROWS).map((s, i) => ({ mark: null, name: whenText(s.from, now, tz), cells: [durationText(s.play_s), ...(counted ? [String(s.contracts)] : []), String(s.drops)], keep: i })),
  };
}

function totalsOf(log: Logbook, now: number, tz?: string): LogView {
  const stints = list(log.stints);
  const u = log.usage && log.usage.since_ms !== null ? log.usage : null;
  const t = missionStats(stints, log.runs, now).totals;
  if (!stints.length && !u && !t.runs) return words('Nothing counted yet');
  const rows: [string, string][] = [];
  if (stints.length) rows.push(['Played', durationText(t.pu_s)]);
  if (log.runs !== null) rows.push(['Contracts done', t.runs ? `${t.complete} of ${t.runs}` : '0']);
  if (stints.length) rows.push(['Drops', String(t.dropped)], ['Servers joined', String(connections(stints))]);
  if (u) rows.push(['Game starts', String(u.launches)], ['In the menu', durationText(u.menu_s)], ['Arena', durationText(u.arena_s)]);
  const since = [t.first_ms, u?.since_ms ?? null].filter((x): x is number => x !== null);
  return { t: 'list', title: since.length ? `Since ${dateText(Math.min(...since), tz)} ${new Date(Math.min(...since)).getFullYear()}` : null, sum: null, head: null, rows: rows.map(([name, v], i) => ({ mark: null, name, cells: [v], keep: i })) };
}

/** The list at `now`; `log` null: not read yet. `names` off: titles and steps by number, for a window that hides places. */
export function logView(of: LogList, log: Logbook | null, now: number, names = true, tz?: string): LogView {
  if (!log) return words(LOG_READING);
  const kept = of === 'sessions' || of === 'totals';
  const off = kept ? log.off.sessions : log.off.missions;
  // What was kept before the switch went off still shows.
  if (off && !(kept && list(log.stints).length)) return turnOn(off);
  if (kept) return log.stints === null ? words('The history could not be read') : of === 'sessions' ? sessionList(log, now, tz) : totalsOf(log, now, tz);
  if (of === 'cooldowns' ? log.cooldowns === null : log.contracts === null) return words(NO_READER);
  return of === 'steps' ? stepsOf(log, names) : of === 'contracts' ? contractsOf(log, now, names) : cooldownsOf(log, now, names);
}

/** The rows as sentences for a screen reader. */
export function spokenLog(v: LogView): string {
  if (v.t === 'words') return v.text;
  const cells = (r: LogRow) => r.cells.map((c, i) => (v.head ? `${v.head[i + 1]} ${c ?? 'not known'}` : (c ?? 'not known'))).join(', ');
  return [[v.title, v.sum].filter(Boolean).join(', '), ...v.rows.map((r) => `${r.name}${v.head && r.mark === 'now' ? ', followed' : ''}: ${cells(r)}`)].filter(Boolean).join('; ');
}

// ---- What fits ------------------------------------------------------------------------------

const LINE = 1.3;
const ROW_PAD = 0.35;
const GAP_EM = 1;
const MARK_EM = 1.9;
/** A name needs this much beside its columns before one of those goes. */
const NAME_EM = 9;
const GROW = 2;
/** What is left of the height goes between the rows, up to this much each. */
const SPREAD_EM = 1;

export interface LogFit {
  px: number;
  /** The rows drawn, in the list's own order, and the lines each name may take. */
  rows: (LogRow & { lines: 1 | 2 })[];
  /** The columns after the name that are drawn. */
  cols: number;
  /** Lines the title may take. */
  title: 1 | 2;
  head: boolean;
  /** Room between two rows beyond their own, em. */
  spread: number;
  /** Rows left out, in words. */
  more: string | null;
}

/**
 * How much of a list a box holds: the look's own size, larger with room to spare (up to twice),
 * down to 11 px; the last columns go before a name has no room. A long name takes a second line
 * wherever the height has one, those that matter most first, and is cut only after that. Too many
 * rows: the ones that matter least go, and the last line says how many.
 */
export function logFit(v: Extract<LogView, { t: 'list' }>, o: { w: number; h: number; px: number; wide?: number; max?: number }): LogFit {
  const wide = o.wide ?? 1;
  const em1 = (chars: number) => textWidth(chars, 1) * wide;
  const colEm = (i: number) => em1(Math.max((v.head?.[i + 1]?.length ?? 0) * 0.85, ...v.rows.map((r) => (r.cells[i] ?? '-').length))) + GAP_EM;
  const mark = v.rows.some((r) => r.mark) ? MARK_EM : 0;
  const names = v.rows.map((r) => em1(r.name.length));
  const longest = Math.max(1, ...names);
  const em = (cols: number) => Array.from({ length: cols }, (_, i) => colEm(i)).reduce((a, b) => a + b, 0) + mark;
  const floor = Math.min(o.px, MIN_WORD_PX);
  let cols = v.rows[0]?.cells.length ?? 0;
  while (cols > 1 && (em(cols) + Math.min(NAME_EM * wide, longest)) * floor > o.w) cols--;
  const limit = Math.max(1, Math.min(v.rows.length, o.max ?? MAX_LOG_ROWS));
  const byKeep = [...v.rows.keys()].sort((a, b) => v.rows[a]!.keep - v.rows[b]!.keep || a - b);
  const titled = v.title !== null || v.sum !== null;
  const titleRoom = (px: number) => o.w - (v.sum ? (em1(v.sum.length) + GAP_EM) * px : 0);
  const titleLong = (px: number) => v.title !== null && em1(v.title.length) * px > titleRoom(px);
  const nameRoom = (px: number) => o.w - em(cols) * px;
  const long = (i: number, px: number) => names[i]! * px > nameRoom(px);
  /** Words break where they do: two lines hold a little less than twice one. */
  const over = (i: number, px: number) => names[i]! * px > nameRoom(px) * 2 - 2 * px;
  const lead = (px: number, head: boolean) => ((titled ? LINE + ROW_PAD : 0) + (head ? LINE * 0.85 : 0)) * px;
  const one = (px: number) => (LINE + ROW_PAD) * px;
  const base = Math.max(floor, Math.min(o.px, o.w / (em(cols) + Math.min(NAME_EM * wide, longest))));
  // The names of the columns go first where the box is low.
  const head = !!v.head && o.h >= lead(base, true) + one(base) * Math.min(3, limit);
  const shown = byKeep.slice(0, limit);
  const second = (px: number) => shown.filter((i) => long(i, px)).length + (titleLong(px) ? 1 : 0);
  /** Every row whole at `px`, the title too. */
  const whole = (px: number) => !shown.some((i) => over(i, px)) && lead(px, head) + one(px) * limit + second(px) * LINE * px <= o.h;
  let px = base;
  // Larger, but never so that a line breaks which did not.
  if (whole(base)) for (let t = Math.floor(base) + 1; t <= o.px * GROW && whole(t) && second(t) <= second(base); t++) px = t;
  // Not whole at the usual size: a smaller one that holds it comes before a cut name.
  else for (let t = base; t >= floor; t -= 0.5) if (whole(t)) { px = t; break; }
  const room = Math.max(1, Math.floor((o.h - lead(px, head)) / one(px)));
  const count = room >= limit ? limit : Math.max(1, room - 1);
  const kept = new Set(byKeep.slice(0, count));
  const left = v.rows.filter((_, i) => !kept.has(i));
  let spare = o.h - lead(px, head) - one(px) * (count + (left.length ? 1 : 0));
  const take = (need: boolean): 1 | 2 => (need && spare >= LINE * px ? ((spare -= LINE * px), 2) : 1);
  const lines = new Map(byKeep.slice(0, count).map((i) => [i, take(long(i, px))] as const));
  const title = take(titleLong(px));
  const more = !left.length ? null : left.every((r) => r.mark === 'done' && r.keep === STEP_WORD.done.keep) ? `+${left.length} done` : `+${left.length} more`;
  const spread = Math.max(0, Math.min(SPREAD_EM, Math.floor((spare / px / (count + 1)) * 100) / 100));
  return { spread, px: Math.round(px * 10) / 10, rows: v.rows.flatMap((r, i) => (kept.has(i) ? [{ ...r, lines: lines.get(i)! }] : [])), cols, title, head, more };
}

// ---- The host -------------------------------------------------------------------------------

export interface LogHost {
  /** What this kind of list needs; null until read. */
  read(of: LogList): Logbook | null;
  /** Read while a list of this kind is on screen; returns the release. */
  hold(of: LogList): () => void;
}
let host: LogHost | null = null;
export const offerLog = (h: LogHost): void => void (host = h);
export const logHost = (): LogHost | null => host;

// ---- The designer's made-up logbook ---------------------------------------------------------

const MIN = 60_000;
export function sampleLog(now: number): Logbook {
  const step = (text: string | null, state: MissionStep['state'], kind: MissionStep['kind'] = null): MissionStep => ({ text, state, kind });
  const stint = (ago_h: number, len_h: number, dropped = false): TelemetryStint => ({ channel: 'LIVE', build: null, shard: 'sample', shard_short: null, region_code: null, region: null, log_started: `s${ago_h}`, joined_ms: now - ago_h * 60 * MIN, left_ms: now - (ago_h - len_h) * 60 * MIN, left_reason: dropped ? 'dropped' : 'leave', uptime_s: len_h * 3600, systems: [], disconnects: dropped ? 1 : 0, dropped });
  const run = (ago_h: number, result: MissionRun['result'] = 'complete'): MissionRun => ({ key: `r${ago_h}`, contract: null, title: null, mission_type: null, accepted_ms: null, ended_ms: now - ago_h * 60 * MIN, dur_s: null, result, shared: false });
  return {
    contracts: [
      {
        title: 'Relay repair at Sample Station',
        shared: false,
        followed: true,
        objective: 'Restart the coolant pumps',
        done: 1,
        total: 3,
        ends: now + 19 * MIN + 41_000,
        steps: [step('Collect the spare parts', 'done', 'pickup'), step('Restart the coolant pumps', 'now'), step('Deliver 0/8 SCU to the depot', 'named', 'dropoff')],
      },
      { title: 'Direct haul, small', shared: false, followed: false, objective: null, done: 1, total: 2, ends: null, steps: [] },
      { title: 'Patrol the outer belt', shared: true, followed: false, objective: null, done: null, total: null, ends: null, steps: [] },
    ],
    started: now - 130 * MIN,
    cooldowns: [
      { title: 'Courier run', earliest: now - 9 * MIN, latest: now - 2 * MIN },
      { title: 'Salvage job', earliest: now - 3 * MIN, latest: now + 4 * MIN + 41_000 },
      { title: 'Bounty, medium', earliest: now + 12 * MIN, latest: now + 19 * MIN },
      { title: 'Direct haul, small', earliest: now + 31 * MIN, latest: null },
    ],
    stints: [stint(26, 2.4), stint(50, 1.2, true), stint(75, 3.7), stint(122, 0.8), stint(170, 2.1)],
    runs: [run(24), run(25), run(49), run(72), run(73), run(74, 'fail'), run(169)],
    usage: { since_ms: now - 200 * 60 * MIN, launches: 9, menu_s: 5400, arena_s: 2700, arena_matches: 3, ships: [] },
    off: { missions: null, sessions: null },
  };
}
