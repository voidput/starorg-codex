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
import type { GameLogSession, MissionCooldowns, MissionStep, MissionsView, MissionRun, TelemetryMissionHistory, TelemetrySessions, TelemetryStint, TelemetryUsage, TelemetryUsageTotals } from '../contract/telemetry.ts';
import { readyStage } from '../missions.ts';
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
  /** The latest objective Game.log named: not said to be the one of now. */
  objective: string | null;
  /** The objective the game shows now, by the live link; null without it. */
  current: string | null;
  done: number | null;
  total: number | null;
  /** `total` is the game's own, by the live link. Else it counts what Game.log named so far and is no total. */
  whole: boolean;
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
  /** The last read went wrong: nothing below is known. */
  failed: boolean;
  /** Null: missions are not read now. */
  contracts: LogContract[] | null;
  /** The start of the game that runs or ran last (`startKey`), by the log's own words. */
  present: string | null;
  cooldowns: LogCooldown[] | null;
  /** Null: not read. */
  stints: readonly TelemetryStint[] | null;
  /** Null: none, not readable, or older logs are still being read in: no count is known. */
  runs: readonly MissionRun[] | null;
  /** The last Clear of the contracts kept. */
  cleared: number | null;
  /** Older logs still to read in. */
  reading: number;
  usage: TelemetryUsageTotals | null;
  /** The setting that is off and has to be on, by the name it has in Settings. */
  off: { missions: string | null; sessions: string | null };
}
const list = <T>(v: readonly T[] | null | undefined): readonly T[] => (Array.isArray(v) ? v : []);

/** One start of the game: its channel and the log's `Log started on` words, as a stint keeps them. */
const startKey = (s: { channel: string | null; log_started: string | null } | null | undefined): string | null => (s?.log_started ? `${s.channel ?? ''} ${s.log_started}` : null);

/** The app's answers a list is made of; null: not asked, or not there. */
export interface LogAnswers {
  missions: Pick<MissionsView, 'active' | 'tracked_contract' | 'backfill_pending'> | null;
  cooldowns: Pick<MissionCooldowns, 'items'> | null;
  sessions: Pick<TelemetrySessions, 'items' | 'backfill_pending' | 'error'> | null;
  history: Pick<TelemetryMissionHistory, 'items' | 'cleared_ms' | 'error'> | null;
  usage: Pick<TelemetryUsage, 'usage' | 'error'> | null;
  game: { session: Pick<GameLogSession, 'channel' | 'log_started'> } | null;
}
export const NO_ANSWERS: LogAnswers = { missions: null, cooldowns: null, sessions: null, history: null, usage: null, game: null };

/** Only what the part shows, out of the app's answers. */
export function logbookOf(o: LogAnswers & {
  failed?: boolean;
  settings: { gamelog: boolean; missions: boolean; sessions: boolean } | null;
}): Logbook {
  const s = o.settings;
  const link = o.missions?.tracked_contract;
  const reading = (o.missions?.backfill_pending ?? 0) + (o.sessions?.backfill_pending ?? 0);
  const runs = o.history && !o.history.error && !o.missions?.backfill_pending ? list(o.history.items) : null;
  const stints = o.sessions ? list(o.sessions.items) : null;
  const need = (on: boolean | undefined, name: string) => (s && !s.gamelog ? 'Read Game.log events' : s && !on ? name : null);
  return {
    failed: o.failed ?? false,
    contracts: o.missions
      ? list(o.missions.active).map((m) => ({ title: m.title, shared: m.shared, followed: m.tracked, objective: m.objective, current: m.tracked === true ? (link?.objective ?? null) : null, done: m.objectives_done, total: m.objectives_total, whole: m.tracked === true && (link?.objectives_total ?? null) !== null, ends: m.expires_ms, steps: list(m.steps) }))
      : null,
    present: startKey(o.game?.session),
    cooldowns: o.cooldowns ? list(o.cooldowns.items).map((c) => ({ title: c.title, earliest: c.earliest_ms, latest: c.latest_ms })) : null,
    stints: stints && (stints.length || !o.sessions?.error) ? stints : null,
    runs: runs?.length ? runs : null,
    cleared: o.history?.cleared_ms ?? null,
    reading,
    usage: o.usage && !o.usage.error ? o.usage.usage : null,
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
export const LOG_FAILED = 'This could not be read. The app tries again';

/** The words of a step's state. "Now" is only the objective the live link shows (`NOW`). `named`: the game named it and logged no more of it, so it is neither to do for certain nor done. */
const NOW = { mark: 'now', word: 'Now', keep: 0 } as const;
export const STEP_WORD: Readonly<Record<MissionStep['state'], { word: string; mark: LogMark; tone?: Tone; keep: number }>> = {
  now: { word: 'In progress', mark: 'open', keep: 1 },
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

/** The step of these words: one that is not done before one that is, since a game can ask the same twice. -1: none. */
function stepAt(c: LogContract, text: string): number {
  const hit = (done: boolean) => c.steps.findIndex((s) => (s.state === 'done') === done && s.text !== null && same(s.text, text));
  const open = hit(false);
  return open >= 0 ? open : hit(true);
}
/**
 * How many steps are done: of the game's own total where the live link gave it and the steps listed
 * do not say otherwise, else only how many Game.log has shown done so far. Null: none.
 */
export function stepCount(c: LogContract): { done: number; of: number | null } | null {
  const done = c.steps.filter((s) => s.state === 'done').length;
  const known = c.steps.filter((s) => s.state !== 'withdrawn').length + (c.current !== null && stepAt(c, c.current) < 0 ? 1 : 0);
  if (c.whole && c.done !== null && c.total !== null && c.total > 0 && known <= c.total && done <= c.done && c.done <= done + c.total - known) return { done: c.done, of: c.total };
  const n = c.steps.length ? done : c.whole ? 0 : (c.done ?? 0);
  return n > 0 ? { done: n, of: null } : null;
}

function stepsOf(log: Logbook, names: boolean): LogView {
  const all = log.contracts ?? [];
  const c = all.find((x) => x.followed === true);
  if (!c) return words(all.some((x) => x.followed === null) ? 'The game does not say which contract it follows' : 'No contract followed');
  const rows: LogRow[] = c.steps.map((s, i) => {
    const w = STEP_WORD[s.state] ?? STEP_WORD.named;
    const text = names && s.text ? stepText(s.text) : null;
    return { mark: w.mark, name: text ?? `${s.kind ? KIND_WORD[s.kind] : 'Step'} ${i + 1}`, cells: [w.word], tone: w.tone, keep: w.keep };
  });
  // The objective the game shows now: the link's own words, newer than the log's. Without the link
  // the log's latest one is a step like the others.
  const text = c.current ?? c.objective;
  if (text) {
    const at = stepAt(c, text);
    const w = c.current !== null ? NOW : STEP_WORD.named;
    if (at < 0) rows.push({ mark: w.mark, name: names ? stepText(text) : `Step ${rows.length + 1}`, cells: [w.word], keep: w.keep });
    else if (c.current !== null && c.steps[at]!.state !== 'done') rows[at] = { mark: NOW.mark, name: names ? stepText(text) : rows[at]!.name, cells: [NOW.word], keep: NOW.keep };
  }
  const n = stepCount(c);
  if (!rows.length) return words('This contract lists no steps');
  return { t: 'list', title: names ? c.title : 'Contract', sum: !n ? null : n.of !== null ? `${n.done} of ${n.of} done` : `${n.done} done so far`, head: null, rows };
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
      const n = stepCount(c);
      const steps = !n ? null : n.of !== null ? `${n.done} of ${n.of}` : `${n.done} done`;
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
/** The next contract to come back, by the soonest time any of them has: an estimate says "about", a latest time "within". */
function nextReady(all: readonly LogCooldown[], now: number): string | null {
  let soonest: { at: number; firm: boolean } | null = null;
  for (const c of all) for (const [at, firm] of [[c.latest, true], [c.earliest, false]] as const) {
    // An estimate at or after the latest time says nothing more.
    if (at === null || at <= now || (!firm && c.latest !== null && at >= c.latest)) continue;
    if (!soonest || at < soonest.at) soonest = { at, firm };
  }
  if (!soonest) return null;
  return soonest.firm ? `Next ready within ${clockLeft(soonest.at - now)}` : `Next ready in about ${span(minutes(soonest.at - now))}`;
}
function cooldownsOf(log: Logbook, now: number, names: boolean): LogView {
  const all = log.cooldowns ?? [];
  if (!all.length) return words('No cooldown running');
  return {
    t: 'list',
    title: nextReady(all, now),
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
  /** Null: not known, as before the first contract kept or the last Clear. */
  contracts: number | null;
  drops: number;
}
/** A run whose end is logged this long after the leave still belongs to it. */
const END_SLACK_MS = 60_000;
/** The sessions kept, newest first: stints of one game start together; one without a start is its own.
 * `read`: contracts were counted from the first moment to the second. */
export function sessionsOf(stints: readonly TelemetryStint[] | null, runs: readonly MissionRun[] | null, now: number, read: readonly [number, number] = [-Infinity, Infinity]): LogSession[] {
  const by = new Map<string, TelemetryStint[]>();
  list(stints).forEach((s, i) => {
    const k = startKey(s) ?? `#${i}`;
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
    out.forEach((s) => (s.contracts = s.from >= read[0] && (s.to ?? now) <= read[1] ? 0 : null));
    // A run belongs to the session it ended in; one that ended in none kept counts for none.
    for (const r of runs) {
      if (r.result !== 'complete' || r.ended_ms === null) continue;
      const s = out.find((x) => x.from <= r.ended_ms! && r.ended_ms! <= (x.to ?? now) + END_SLACK_MS);
      if (s && s.contracts !== null) s.contracts++;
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
const dateText = (ms: number, tz?: string, year = false): string => new Intl.DateTimeFormat('en-GB', { timeZone: tz, day: 'numeric', month: 'short', ...(year ? { year: 'numeric' } : {}) }).format(ms);

const endsOf = (runs: readonly MissionRun[]): number[] => runs.flatMap((r) => (r.ended_ms === null ? [] : [r.ended_ms]));
const least = (all: readonly number[]): number => all.reduce((a, b) => Math.min(a, b), Infinity);
const readingText = (log: Logbook): string | null => (log.reading > 0 ? 'Older logs are still being read' : null);

function sessionList(log: Logbook, now: number, tz?: string): LogView {
  const ends = endsOf(list(log.runs));
  // Before the oldest contract kept or the last Clear none was counted, nor after the newest with Missions off.
  const until = log.off.missions ? ends.reduce((a, b) => Math.max(a, b), -Infinity) : Infinity;
  // What this start of the game holds is the Session panel's, not an earlier session.
  const past = list(log.stints).filter((s) => log.present === null || startKey(s) !== log.present);
  const all = sessionsOf(past, log.runs, now, [Math.max(least(ends), log.cleared ?? -Infinity), until]).filter((s) => s.to !== null).slice(0, MAX_LOG_ROWS);
  if (!all.length) return words(readingText(log) ?? 'No earlier session kept yet');
  const counted = all.some((s) => s.contracts !== null);
  return {
    t: 'list',
    title: readingText(log),
    sum: null,
    head: ['Session', 'Played', ...(counted ? ['Contracts'] : []), 'Drops'],
    rows: all.map((s, i) => ({ mark: null, name: whenText(s.from, now, tz), cells: [durationText(s.play_s), ...(counted ? [s.contracts === null ? null : String(s.contracts)] : []), String(s.drops)], keep: i })),
  };
}

function totalsOf(log: Logbook, now: number, tz?: string): LogView {
  const stints = list(log.stints);
  const runs = list(log.runs);
  const u = log.usage && log.usage.since_ms !== null ? log.usage : null;
  // Each kept from its own day on.
  const groups: { since: number; rows: [string, string][] }[] = [];
  if (stints.length) {
    const own = sessionsOf(stints, null, now);
    const sum = (of: (s: LogSession) => number) => own.reduce((n, s) => n + of(s), 0);
    groups.push({ since: least(stints.map((s) => s.joined_ms)), rows: [['Played', durationText(sum((s) => s.play_s))], ['Drops', String(sum((s) => s.drops))], ['Servers joined', String(connections(stints))]] });
  }
  const ends = endsOf(runs);
  if (ends.length) groups.push({ since: least(ends), rows: [['Contracts done', `${runs.filter((r) => r.result === 'complete').length} of ${runs.length}`]] });
  if (u) groups.push({ since: u.since_ms!, rows: [['Game starts', String(u.launches)], ['In the menu', durationText(u.menu_s)], ['Arena', durationText(u.arena_s)]] });
  if (!groups.length) return words(readingText(log) ?? 'Nothing counted yet');
  const date = (ms: number) => dateText(ms, tz, true);
  const first = date(groups[0]!.since);
  const rows = groups.flatMap((g) => g.rows.map(([name, v]) => [date(g.since) === first ? name : `${name}, since ${date(g.since)}`, v] as const));
  return { t: 'list', title: `Since ${first}`, sum: log.reading > 0 ? 'reading older logs' : null, head: null, rows: rows.map(([name, v], i) => ({ mark: null, name, cells: [v], keep: i })) };
}

/** The list at `now`; `log` null: not read yet. `names` off: titles and steps by number, for a window that hides places. */
export function logView(of: LogList, log: Logbook | null, now: number, names = true, tz?: string): LogView {
  if (!log) return words(LOG_READING);
  const kept = of === 'sessions' || of === 'totals';
  const off = kept ? log.off.sessions : log.off.missions;
  // What was kept before the switch went off still shows.
  if (off && !(kept && list(log.stints).length)) return turnOn(off);
  if (log.failed) return words(LOG_FAILED);
  if (kept) return log.stints === null ? words('The history could not be read') : of === 'sessions' ? sessionList(log, now, tz) : totalsOf(log, now, tz);
  if (of === 'cooldowns' ? log.cooldowns === null : log.contracts === null) return words(NO_READER);
  return of === 'steps' ? stepsOf(log, names) : of === 'contracts' ? contractsOf(log, now, names) : cooldownsOf(log, now, names);
}

/** What a screen reader gets: the head line, and one sentence a row. */
export function spokenLog(v: Extract<LogView, { t: 'list' }>): { title: string; rows: string[] } {
  const cells = (r: LogRow) => r.cells.map((c, i) => (v.head ? `${v.head[i + 1]} ${c ?? 'not known'}` : (c ?? 'not known'))).join(', ');
  return { title: [v.title, v.sum].filter(Boolean).join(', '), rows: v.rows.map((r) => `${r.name}${v.head && r.mark === 'now' ? ', followed' : ''}: ${cells(r)}`) };
}
/** The time a list is worked out for: the kept ones go by the minute, so a long history is not counted each second. */
export const logTime = (of: LogList, now: number): number => (of === 'sessions' || of === 'totals' ? Math.floor(now / 60_000) * 60_000 : now);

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

/** The commands a list reads (`telemetryApi`). */
export interface LogApi {
  missions(): Promise<MissionsView | null>;
  missionCooldowns(): Promise<MissionCooldowns | null>;
  missionHistory(): Promise<TelemetryMissionHistory>;
  sessions(): Promise<TelemetrySessions>;
  usage(): Promise<TelemetryUsage>;
  gamelog(): Promise<{ session: GameLogSession } | null>;
}
/** The cooldowns are worked out from the whole history: asked when a contract changed, else this often (as MissionsPanel.svelte). */
const COOLDOWNS_MS = 15_000;
/** Reads what runs now; `reset` when nobody looks any more. */
export function liveReader(api: LogApi, clock: () => number = Date.now): { read(): Promise<LogAnswers>; reset(): void } {
  let seen = '';
  let at = 0;
  let cooldowns: MissionCooldowns | null = null;
  const reset = () => ((seen = ''), (cooldowns = null));
  return {
    reset,
    async read() {
      const missions = await api.missions();
      if (!missions) reset();
      else {
        const mark = `${missions.version}/${missions.history_rev}`;
        const t = clock();
        if (mark !== seen || t - at >= COOLDOWNS_MS) {
          cooldowns = await api.missionCooldowns();
          [seen, at] = [mark, t];
        }
      }
      return { ...NO_ANSWERS, missions, cooldowns };
    },
  };
}
export async function readKept(api: LogApi): Promise<LogAnswers> {
  const [missions, sessions, history, usage, game] = await Promise.all([api.missions(), api.sessions(), api.missionHistory(), api.usage(), api.gamelog()]);
  return { ...NO_ANSWERS, missions, sessions, history, usage, game };
}
/** Holds a poller; `empty` when the last holder lets go, so a page opened again starts with "Reading". */
export function holdOrEmpty(p: { hold(): () => void; readonly holders: number }, empty: () => void): () => void {
  const release = p.hold();
  let held = true;
  return () => {
    if (!held) return;
    held = false;
    release();
    if (p.holders === 0) empty();
  };
}

// ---- The designer's made-up logbook ---------------------------------------------------------

const MIN = 60_000;
export function sampleLog(now: number): Logbook {
  const step = (text: string | null, state: MissionStep['state'], kind: MissionStep['kind'] = null): MissionStep => ({ text, state, kind });
  const stint = (ago_h: number, len_h: number, dropped = false): TelemetryStint => ({ channel: 'LIVE', build: null, shard: 'sample', shard_short: null, region_code: null, region: null, log_started: `s${ago_h}`, joined_ms: now - ago_h * 60 * MIN, left_ms: now - (ago_h - len_h) * 60 * MIN, left_reason: dropped ? 'dropped' : 'leave', uptime_s: len_h * 3600, systems: [], disconnects: dropped ? 1 : 0, dropped });
  const run = (ago_h: number, result: MissionRun['result'] = 'complete'): MissionRun => ({ key: `r${ago_h}`, contract: null, title: null, mission_type: null, accepted_ms: null, ended_ms: now - ago_h * 60 * MIN, dur_s: null, result, shared: false });
  return {
    failed: false,
    contracts: [
      {
        title: 'Relay repair at Sample Station',
        shared: false,
        followed: true,
        objective: 'Restart the coolant pumps',
        current: 'Restart the coolant pumps',
        done: 1,
        total: 3,
        whole: true,
        ends: now + 19 * MIN + 41_000,
        steps: [step('Collect the spare parts', 'done', 'pickup'), step('Restart the coolant pumps', 'now'), step('Deliver 0/8 SCU to the depot', 'named', 'dropoff')],
      },
      { title: 'Direct haul, small', shared: false, followed: false, objective: null, current: null, done: 1, total: 2, whole: false, ends: null, steps: [] },
      { title: 'Patrol the outer belt', shared: true, followed: false, objective: null, current: null, done: null, total: null, whole: false, ends: null, steps: [] },
    ],
    present: null,
    cleared: null,
    reading: 0,
    cooldowns: [
      { title: 'Courier run', earliest: now - 9 * MIN, latest: now - 2 * MIN },
      { title: 'Salvage job', earliest: now - 3 * MIN, latest: now + 4 * MIN + 41_000 },
      { title: 'Bounty, medium', earliest: now + 12 * MIN, latest: now + 19 * MIN },
      { title: 'Direct haul, small', earliest: now + 31 * MIN, latest: null },
    ],
    stints: [stint(26, 2.4), stint(50, 1.2, true), stint(75, 3.7), stint(122, 0.8), stint(170, 2.1)],
    runs: [run(24), run(25), run(49), run(72), run(73), run(74, 'fail'), run(169.9)],
    usage: { since_ms: now - 170 * 60 * MIN, launches: 9, menu_s: 5400, arena_s: 2700, arena_matches: 3, ships: [] },
    off: { missions: null, sessions: null },
  };
}
