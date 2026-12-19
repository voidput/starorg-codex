/**
 * Live telemetry -> Missions (experimental, "Missions"; docs/telemetry-missions.md): the pure
 * helpers of the Missions and Mission stats panels. No IPC, no DOM.
 *
 * - Labels and tones of results and server health.
 * - Cooldown text per decision 15: the latest time is the firm bound, the earliest is shown as
 *   an estimate only, never as "available".
 * - Money as whole aUEC: only the session's wallet changes and payouts (never a balance).
 * - `missionStats`: the stats view, computed here from the two capped history files (the join
 *   history's stints and the mission run history), no database. Days are local days.
 */
import type { StatusTone } from './format';
import type { HealthLevel, LeftReason, MissionCooldown, MissionResult, MissionRun, TelemetryStint } from './contract/telemetry';
import { durationText } from './telemetry.ts';

export const RESULT_VIEW: Record<MissionResult, { label: string; tone: StatusTone; hint: string }> = {
  complete: { label: 'Complete', tone: 'success', hint: 'Completed' },
  fail: { label: 'Failed', tone: 'destructive', hint: 'The contract failed' },
  abandon: { label: 'Abandoned', tone: 'warning', hint: 'You abandoned it' },
  withdrawn: { label: 'Withdrawn', tone: 'muted', hint: 'The game withdrew it' },
  expired: { label: 'Expired', tone: 'muted', hint: 'It ran out of time' },
};

export const HEALTH_VIEW: Record<HealthLevel, { label: string; tone: StatusTone; hint: string }> = {
  ok: { label: 'Server OK', tone: 'success', hint: 'Nothing bad logged' },
  degraded: { label: 'Server degraded', tone: 'warning', hint: 'Some inventory requests failed, the hub link is down, or a connection dropped' },
  bad: { label: 'Server bad', tone: 'destructive', hint: 'Many inventory requests failed, or connections dropped' },
  unknown: { label: 'Not on a PU server', tone: 'muted', hint: 'Not on a Persistent Universe server and no drop in the last hour: nothing to judge' },
};

/** `12 min`, `1 h 05 min`, `45 s` for a wait in ms (rounded up to the minute past a minute). */
export function waitText(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.ceil(s / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

/** `in 12 min` / `12 min ago`. */
export function relText(at: number, now: number): string {
  return at >= now ? `in ${waitText(at - now)}` : `${waitText(now - at)} ago`;
}

export interface CooldownLine {
  /** The main words: when it is back. */
  text: string;
  tone: StatusTone;
  /** Past its firm latest time: back on the board. */
  back: boolean;
  /** Where the times come from, in words. */
  basis: string;
}

const BASIS_TEXT: Record<MissionCooldown['basis'], string> = {
  gamedata: 'game data',
  config: 'your list (config.toml) or the packaged one',
  observed: 'your own runs (shortest gap seen)',
  none: 'no timer known',
};

/** A cooldown row in words. Earliest: an estimate. Latest: the firm bound (decision 15). */
export function cooldownLine(c: Pick<MissionCooldown, 'earliest_ms' | 'latest_ms' | 'basis'>, now: number): CooldownLine {
  const basis = BASIS_TEXT[c.basis];
  if (c.latest_ms !== null && now >= c.latest_ms) return { text: 'Back on the board', tone: 'success', back: true, basis };
  if (c.latest_ms !== null) {
    const latest = `back ${relText(c.latest_ms, now)} at the latest`;
    if (c.earliest_ms !== null && now < c.earliest_ms) return { text: `Maybe ${relText(c.earliest_ms, now)} (estimate), ${latest}`, tone: 'muted', back: false, basis };
    return { text: `Maybe back now (estimate), ${latest}`, tone: 'info', back: false, basis };
  }
  if (c.earliest_ms !== null) {
    if (now < c.earliest_ms) return { text: `Maybe ${relText(c.earliest_ms, now)} (estimate)`, tone: 'muted', back: false, basis };
    return { text: 'Maybe back now (estimate)', tone: 'info', back: false, basis };
  }
  return { text: 'No timer known', tone: 'muted', back: false, basis };
}

/** `12,500 aUEC`; `signed`: `+12,500 aUEC` / `−1,200 aUEC`; `—` without one. */
export function auec(n: number | null | undefined, signed = false): string {
  if (n === null || n === undefined || !Number.isFinite(n)) return '—';
  const abs = Math.abs(Math.round(n)).toLocaleString('en-US');
  const sign = n < 0 ? '−' : signed && n > 0 ? '+' : '';
  return `${sign}${abs} aUEC`;
}

/** A number with its own sign: `+50`, `-50`, `0`. */
export function signed(n: number): string {
  return n > 0 ? `+${n}` : String(n);
}

/** How a payout is guessed, in words (the Missions panel shows it under the earnings). */
export const PAYOUT_RULE =
  'Payouts are estimates: a wallet rise from 5 seconds before to 2 minutes after one of your own completed contracts ended is counted as its payout, so a sale or refund in that window counts too.';

/** `2/3 objectives` or null. */
export function objectivesText(done: number | null, total: number | null): string | null {
  if (done === null || total === null || total === 0) return null;
  return `${done}/${total} objective${total === 1 ? '' : 's'}`;
}

/** The wallet series as an SVG polyline path in a `w` x `h` box (null: fewer than 2 points). */
export function netPath(series: readonly (readonly [number, number])[] | null | undefined, w: number, h: number): string | null {
  if (!Array.isArray(series) || series.length < 2) return null;
  const t0 = series[0]![0];
  const t1 = series[series.length - 1]![0];
  const vs = series.map((p) => p[1]);
  const lo = Math.min(0, ...vs);
  const hi = Math.max(0, ...vs);
  const span = t1 - t0 || 1;
  const range = hi - lo || 1;
  const x = (t: number) => (((t - t0) / span) * w).toFixed(1);
  const y = (v: number) => (h - ((v - lo) / range) * h).toFixed(1);
  return series.map(([t, v], i) => `${i ? 'L' : 'M'}${x(t)},${y(v)}`).join(' ');
}

// ---- Stats over the two history files ---------------------------------------------------

export interface StatsTotals {
  /** The oldest join or run end held, Unix ms. */
  first_ms: number | null;
  /** Time on Persistent Universe shards (the stints' uptime), seconds. */
  pu_s: number;
  stints: number;
  shards: number;
  /** Disconnects counted in the stints. */
  disconnects: number;
  /** Stints that ended with a dropped connection. */
  dropped: number;
  /** Drops per 10 hours on shards (null under an hour of play). */
  drops_per_10h: number | null;
  median_stint_s: number | null;
  longest_stint_s: number | null;
  runs: number;
  complete: number;
  /** Someone else's contracts you joined. */
  shared: number;
}

export interface StatsDay {
  /** `YYYY-MM-DD`, local. */
  day: string;
  play_s: number;
  runs: number;
  complete: number;
}

export interface StatsContract {
  contract: string;
  title: string | null;
  runs: number;
  complete: number;
  fail: number;
  abandon: number;
  last_ms: number | null;
  /** Median duration of the completed runs, seconds. */
  median_dur_s: number | null;
}

export interface StatsRegion {
  region: string;
  time_s: number;
  stints: number;
  disconnects: number;
  drops_per_10h: number | null;
}

export interface MissionStats {
  totals: StatsTotals;
  /** How shard stints ended, most first. */
  ends: { reason: LeftReason | 'open'; n: number }[];
  regions: StatsRegion[];
  /** The last `days` local days with play or runs, newest first. */
  days: StatsDay[];
  /** Your own contracts (not shared) by runs, at most 12. */
  contracts: StatsContract[];
}

function median(xs: number[]): number | null {
  if (xs.length === 0) return null;
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m]! : (s[m - 1]! + s[m]!) / 2;
}

/** A stint's length in seconds (its uptime, else its join to its end). */
function stintSeconds(s: TelemetryStint): number {
  if (s.uptime_s !== null && Number.isFinite(s.uptime_s) && s.uptime_s >= 0) return s.uptime_s;
  return s.left_ms !== null && s.left_ms >= s.joined_ms ? (s.left_ms - s.joined_ms) / 1000 : 0;
}

/** `YYYY-MM-DD` of a Unix-ms time in local time (or `tz`). */
export function dayOf(ms: number, tz?: string): string {
  return new Date(ms).toLocaleDateString('en-CA', { timeZone: tz });
}

const per10h = (n: number, s: number) => (s > 3600 ? Math.round((n / (s / 36000)) * 100) / 100 : null);

/**
 * The stats view from the join history (`stints`) and the mission run history (`runs`), both
 * as their commands list them. `days`: how many local days back the day table goes.
 */
export function missionStats(stints: readonly TelemetryStint[] | null | undefined, runs: readonly MissionRun[] | null | undefined, now: number, days = 14, tz?: string): MissionStats {
  const st = Array.isArray(stints) ? stints : [];
  const rs = Array.isArray(runs) ? runs : [];
  const lens = st.map(stintSeconds);
  const pu_s = lens.reduce((a, b) => a + b, 0);
  const disconnects = st.reduce((a, s) => a + (s.disconnects ?? 0), 0);
  const dropped = st.filter((s) => s.dropped).length;
  const firsts = [...st.map((s) => s.joined_ms), ...rs.map((r) => r.ended_ms).filter((x): x is number => x !== null)];
  const totals: StatsTotals = {
    first_ms: firsts.length ? Math.min(...firsts) : null,
    pu_s: Math.round(pu_s),
    stints: st.length,
    shards: new Set(st.map((s) => s.shard)).size,
    disconnects,
    dropped,
    drops_per_10h: per10h(dropped, pu_s),
    median_stint_s: median(lens.filter((x) => x > 60)),
    longest_stint_s: lens.length ? Math.max(...lens) : null,
    runs: rs.length,
    complete: rs.filter((r) => r.result === 'complete').length,
    shared: rs.filter((r) => r.shared).length,
  };

  const endCount = new Map<LeftReason | 'open', number>();
  for (const s of st) {
    const k = s.left_reason ?? 'open';
    endCount.set(k, (endCount.get(k) ?? 0) + 1);
  }
  const ends = [...endCount].map(([reason, n]) => ({ reason, n })).sort((a, b) => b.n - a.n || a.reason.localeCompare(b.reason));

  const reg = new Map<string, StatsRegion>();
  st.forEach((s, i) => {
    const name = s.region ?? s.region_code?.toUpperCase() ?? 'Unknown';
    const r = reg.get(name) ?? { region: name, time_s: 0, stints: 0, disconnects: 0, drops_per_10h: null };
    r.time_s += lens[i]!;
    r.stints += 1;
    r.disconnects += s.dropped ? 1 : 0;
    reg.set(name, r);
  });
  const regions = [...reg.values()].map((r) => ({ ...r, time_s: Math.round(r.time_s), drops_per_10h: per10h(r.disconnects, r.time_s) })).sort((a, b) => b.time_s - a.time_s);

  const since = now - days * 86_400_000;
  const dayMap = new Map<string, StatsDay>();
  const dayRow = (d: string) => dayMap.get(d) ?? dayMap.set(d, { day: d, play_s: 0, runs: 0, complete: 0 }).get(d)!;
  st.forEach((s, i) => {
    if (s.joined_ms >= since) dayRow(dayOf(s.joined_ms, tz)).play_s += lens[i]!;
  });
  for (const r of rs) {
    if (r.ended_ms === null || r.ended_ms < since) continue;
    const d = dayRow(dayOf(r.ended_ms, tz));
    d.runs += 1;
    if (r.result === 'complete') d.complete += 1;
  }
  const dayList = [...dayMap.values()].map((d) => ({ ...d, play_s: Math.round(d.play_s) })).sort((a, b) => b.day.localeCompare(a.day));

  const byContract = new Map<string, { c: StatsContract; durs: number[] }>();
  for (const r of rs) {
    if (r.shared || !r.contract) continue;
    const e: { c: StatsContract; durs: number[] } = byContract.get(r.contract) ?? { c: { contract: r.contract, title: null, runs: 0, complete: 0, fail: 0, abandon: 0, last_ms: null, median_dur_s: null }, durs: [] };
    e.c.runs += 1;
    if (r.result === 'complete') {
      e.c.complete += 1;
      if (r.dur_s !== null && r.dur_s > 0) e.durs.push(r.dur_s);
    }
    if (r.result === 'fail') e.c.fail += 1;
    if (r.result === 'abandon') e.c.abandon += 1;
    if (r.ended_ms !== null && (e.c.last_ms === null || r.ended_ms > e.c.last_ms)) {
      e.c.last_ms = r.ended_ms;
      e.c.title = r.title ?? e.c.title;
    } else if (e.c.title === null) e.c.title = r.title;
    byContract.set(r.contract, e);
  }
  const contracts = [...byContract.values()]
    .map(({ c, durs }) => {
      const m = median(durs);
      return { ...c, median_dur_s: m === null ? null : Math.round(m) };
    })
    .sort((a, b) => b.runs - a.runs || (b.last_ms ?? 0) - (a.last_ms ?? 0))
    .slice(0, 12);

  return { totals, ends, regions, days: dayList, contracts };
}

/** `3h 05m` for a stats total (seconds). */
export const hoursText = (s: number | null | undefined) => durationText(s);
