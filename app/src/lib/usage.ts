// Live telemetry -> Stats and the away view (docs/plans/specs/telemetry-xeon-port.md, package
// D): play time in the PU, the arena and at the menu, launches, connections, the servers with
// most time, ships and seats by time, and what the Now tab shows while you are away from the
// PU. Pure: no clock (callers pass `now`), no store; missing values read "unknown", never 0.
import type { ArenaInfo, GameLogView, MissionPlace, MissionWallet, ShipUse, SessionSummary, TelemetryContext, TelemetryMissionHistory, TelemetryStint, TelemetryUsageTotals } from './contract/telemetry';
import { auec, missionStats } from './missions.ts';
import { durationText, shipLabel, type PagePhase, type StatusHero } from './telemetry.ts';

/** What a missing value reads (never 0). */
export const UNKNOWN = 'unknown';

/** Rows of the servers, ships and seats tables. */
export const SERVERS_SHOWN = 6;
export const SHIPS_SHOWN = 6;
export const SEATS_SHOWN = 4;

/** Game.log not written for this long and no live frame: the game is closed (Rust `missions::CLOSED_LOG_AGE_MS`). */
export const CLOSED_LOG_AGE_MS = 300_000;

/** The totals hold something (a fresh or cleared file holds nothing). */
export function usageHeld(u: TelemetryUsageTotals | null | undefined): boolean {
  return !!u && (u.launches > 0 || u.arena_matches > 0 || u.menu_s > 0 || u.arena_s > 0 || (Array.isArray(u.ships) && u.ships.length > 0));
}

/** The time of a stint in seconds (its uptime, else its join to its end; open: 0). */
function stintSeconds(s: TelemetryStint): number {
  if (s.uptime_s !== null && Number.isFinite(s.uptime_s) && s.uptime_s >= 0) return s.uptime_s;
  return s.left_ms !== null && s.left_ms >= s.joined_ms ? (s.left_ms - s.joined_ms) / 1000 : 0;
}

/**
 * Connections: stints whose predecessor in the same game start (`log_started`) did not end with
 * a shard change (a shard change keeps the connection). A stint without a game start is a
 * connection of its own.
 */
export function connections(stints: readonly TelemetryStint[] | null | undefined): number {
  const st = Array.isArray(stints) ? [...stints].sort((a, b) => a.joined_ms - b.joined_ms) : [];
  const last = new Map<string, TelemetryStint>();
  let n = 0;
  for (const s of st) {
    const prev = s.log_started === null ? undefined : last.get(s.log_started);
    if (!prev || prev.left_reason !== 'shard_change') n += 1;
    if (s.log_started !== null) last.set(s.log_started, s);
  }
  return n;
}

/** One server (shard) with its time, visits and drops. */
export interface ServerRow {
  server: string;
  time_s: number;
  visits: number;
  dropped: number;
}

/** The servers with most time: stints grouped by their short shard name, most time first (then visits, name), at most `max`. */
export function serverRows(stints: readonly TelemetryStint[] | null | undefined, max = SERVERS_SHOWN): ServerRow[] {
  const by = new Map<string, ServerRow>();
  for (const s of Array.isArray(stints) ? stints : []) {
    const name = s.shard_short ?? s.shard;
    if (!name) continue;
    const r = by.get(name) ?? { server: name, time_s: 0, visits: 0, dropped: 0 };
    r.time_s += stintSeconds(s);
    r.visits += 1;
    r.dropped += s.dropped ? 1 : 0;
    by.set(name, r);
  }
  return [...by.values()]
    .map((r) => ({ ...r, time_s: Math.round(r.time_s) }))
    .sort((a, b) => b.time_s - a.time_s || b.visits - a.visits || a.server.localeCompare(b.server))
    .slice(0, max);
}

/** One ship class with its seat time (every role and seat) and flights. */
export interface ShipRow {
  class: string;
  /** The class as shown (`MOCK Fighter`). */
  name: string;
  seconds: number;
  flights: number;
}

/** A class as shown: underscores as spaces, an entity number cut off. */
export function classText(c: string): string {
  return (shipLabel(c) ?? c).replace(/_/g, ' ');
}

/** Ships flown most: the usage rows grouped by class, most time first (then flights, name), at most `max`. */
export function shipRows(ships: readonly ShipUse[] | null | undefined, max = SHIPS_SHOWN): ShipRow[] {
  const by = new Map<string, ShipRow>();
  for (const s of Array.isArray(ships) ? ships : []) {
    const r = by.get(s.class) ?? { class: s.class, name: classText(s.class), seconds: 0, flights: 0 };
    r.seconds += Number.isFinite(s.seconds) ? s.seconds : 0;
    r.flights += s.flights;
    by.set(s.class, r);
  }
  return [...by.values()]
    .map((r) => ({ ...r, seconds: Math.round(r.seconds) }))
    .sort((a, b) => b.seconds - a.seconds || b.flights - a.flights || a.name.localeCompare(b.name))
    .slice(0, max);
}

const ROLE_WORD: Record<string, string> = { pilot: 'Pilot', gunner: 'Gunner', crew: 'Crew' };

/** One seat (its label, else the role) with its time over every ship. */
export interface SeatRow {
  seat: string;
  seconds: number;
  ships: number;
}

/** Seats by time: the usage rows grouped by seat label (else the role in words), most time first, at most `max`. */
export function seatRows(ships: readonly ShipUse[] | null | undefined, max = SEATS_SHOWN): SeatRow[] {
  const by = new Map<string, { seat: string; seconds: number; classes: Set<string> }>();
  for (const s of Array.isArray(ships) ? ships : []) {
    if (!(s.seconds > 0)) continue;
    const seat = s.seat ?? ROLE_WORD[s.role] ?? s.role;
    const r = by.get(seat) ?? { seat, seconds: 0, classes: new Set<string>() };
    r.seconds += s.seconds;
    r.classes.add(s.class);
    by.set(seat, r);
  }
  return [...by.values()]
    .map((r) => ({ seat: r.seat, seconds: Math.round(r.seconds), ships: r.classes.size }))
    .sort((a, b) => b.seconds - a.seconds || a.seat.localeCompare(b.seat))
    .slice(0, max);
}

/** The Play time card's numbers. Usage numbers are null before anything was counted (the file is new). */
export interface Playtime {
  /** Time on PU shards (the stints), seconds. */
  pu_s: number;
  /** null: no usage counted yet. */
  arena_s: number | null;
  arena_matches: number | null;
  menu_s: number | null;
  launches: number | null;
  connections: number;
  shards: number;
  /** The median stay over a minute. */
  typical_stay_s: number | null;
  /** When the usage numbers start counting (Unix ms). */
  usage_since_ms: number | null;
  servers: ServerRow[];
}

/** The Play time card from the join history and the long-term totals. */
export function playtime(stints: readonly TelemetryStint[] | null | undefined, usage: TelemetryUsageTotals | null | undefined, now: number): Playtime {
  const t = missionStats(stints, [], now).totals;
  const counted = !!usage && usage.since_ms !== null;
  return {
    pu_s: t.pu_s,
    arena_s: counted ? Math.round(usage.arena_s) : null,
    arena_matches: counted ? usage.arena_matches : null,
    menu_s: counted ? Math.round(usage.menu_s) : null,
    launches: counted ? usage.launches : null,
    connections: connections(stints),
    shards: t.shards,
    typical_stay_s: t.median_stint_s,
    usage_since_ms: usage?.since_ms ?? null,
    servers: serverRows(stints),
  };
}

// ---- Away view ------------------------------------------------------------------------------

/** What the Now tab shows instead of the live body: the game closed, at the main menu, loading, or an Arena Commander match. */
export type AwayKind = 'closed' | 'menu' | 'loading' | 'arena';

/**
 * Where you are when not in the PU (null: in the PU, or nothing to tell). `closed`: no live
 * frame and Game.log not written for 5 minutes (the `game_closed` rule; no file time, as for
 * the mock's lines, is never closed); `menu` and `loading` from the live context; `arena`
 * from the missions fold's place.
 */
export function awayView(s: { context: TelemetryContext | null | undefined; place: MissionPlace | null | undefined; gamelog: Pick<GameLogView, 'log_written_ms'> | null | undefined; liveFrame: boolean; now: number }): AwayKind | null {
  const written = s.gamelog?.log_written_ms ?? null;
  if (!s.liveFrame && written !== null && s.now - written > CLOSED_LOG_AGE_MS) return 'closed';
  if (s.liveFrame && s.context?.mode === 'menu') return 'menu';
  if (s.liveFrame && s.context?.mode === 'loading') return 'loading';
  if (s.place === 'arena') return 'arena';
  return null;
}

/**
 * Whether the cockpit shows the away card (`kind`) rather than the setup hero or the live body.
 * The hero wins whenever it carries an action or a problem ("One line is missing in USER.cfg"
 * with Settings, "Cannot read this build" with Start, "Cannot reach the game", Stopped), except
 * the optional displayinfo hint ("Waiting for the game", muted, with Settings).
 * `closed` shows only in the plain waiting phase with the USER.cfg line set (or with no hero);
 * `menu` and `loading` only without a ship (the context lags the frame a little).
 */
export function awayShown(kind: Exclude<AwayKind, 'arena'> | null, s: { phase: PagePhase; hero: Pick<StatusHero, 'action' | 'tone' | 'steps'> | null; inShip: boolean }): boolean {
  if (kind === null) return false;
  const h = s.hero;
  const steps = h && Array.isArray(h.steps) ? h.steps : [];
  // A muted hero with Settings is only the optional displayinfo hint: it does not hide the away card.
  const hint = !!h && h.action === 'settings' && h.tone === 'muted';
  if (h && ((h.action !== null && !hint) ||h.tone === 'warning' || h.tone === 'destructive' || steps.some((x) => x.state === 'problem'))) return false;
  if (kind === 'closed') return h === null || (s.phase === 'waiting' && steps.some((x) => x.id === 'line' && x.state === 'done'));
  return !s.inShip;
}

/** The run history's rows and completed runs (the Stats tab's count and the away block's "Contracts completed"). */
export function historyCounts(h: Pick<TelemetryMissionHistory, 'items'> | null | undefined): { runs: number; complete: number } {
  const items = Array.isArray(h?.items) ? h.items : [];
  return { runs: items.length, complete: items.filter((r) => r.result === 'complete').length };
}

/**
 * When the screen reads the run history again for the away block: on open, whenever its
 * revision moves (a run ended, a backup read, a Clear) and whenever you go away (so a count
 * read long ago is not shown). A primitive, for an effect's key.
 */
export function historyReadKey(rev: number | null | undefined, away: AwayKind | null): string {
  return `${rev ?? 'none'}:${away === null ? 'here' : 'away'}`;
}

export const AWAY_TITLE: Record<Exclude<AwayKind, 'arena'>, string> = {
  closed: 'The game is closed',
  menu: 'Main menu',
  loading: 'Loading',
};

/** One labelled number of the away block. */
export interface AwayItem {
  id: string;
  label: string;
  text: string;
}

/** The away block: the state in words, since when, the last session (only what is known), four long-term numbers. */
export interface AwayBlock {
  title: string;
  /** "For 12m 03s" (null: not known). */
  since: string | null;
  last: AwayItem[];
  totals: AwayItem[];
}

/**
 * The away block for `closed`, `menu` or `loading`. `since_ms`: when that state began (the
 * context's commit, or Game.log's last write once closed). `summary`/`wallet`: this session's
 * (missions fold; null with Missions off). `complete`: contracts completed in the run history
 * (null: not read).
 */
export function awayBlock(
  kind: Exclude<AwayKind, 'arena'>,
  s: {
    since_ms: number | null;
    summary: Pick<SessionSummary, 'play_s'> | null | undefined;
    wallet: Pick<MissionWallet, 'net' | 'partial'> | null | undefined;
    stints: readonly TelemetryStint[] | null | undefined;
    complete: number | null;
    usage: TelemetryUsageTotals | null | undefined;
    now: number;
  },
): AwayBlock {
  const last: AwayItem[] = [];
  if (s.summary?.play_s != null) last.push({ id: 'played', label: 'Played', text: durationText(s.summary.play_s) });
  if (s.wallet?.net != null) last.push({ id: 'net', label: 'Net', text: `${auec(s.wallet.net, true)}${s.wallet.partial ? ' (partial)' : ''}` });
  const st = Array.isArray(s.stints) ? s.stints : [];
  const t = missionStats(st, [], s.now).totals;
  const top = shipRows(s.usage?.ships, 1)[0];
  return {
    title: AWAY_TITLE[kind],
    since: s.since_ms !== null && s.now >= s.since_ms ? `For ${durationText((s.now - s.since_ms) / 1000)}` : null,
    last,
    totals: [
      { id: 'pu', label: 'Time in the PU', text: st.length ? durationText(t.pu_s) : UNKNOWN },
      { id: 'sessions', label: 'Sessions', text: st.length ? String(t.stints) : UNKNOWN },
      { id: 'complete', label: 'Contracts completed', text: s.complete === null ? UNKNOWN : String(s.complete) },
      { id: 'ship', label: 'Most flown ship', text: top && top.seconds > 0 ? `${top.name} (${durationText(top.seconds)})` : UNKNOWN },
    ],
  };
}

/** The arena chip: "Arena Commander: Free Flight · Mock Map" with this match's deaths and ships lost. */
export function arenaChip(a: ArenaInfo | null | undefined): { text: string; counts: string } | null {
  if (!a) return null;
  const where = [a.mode, a.map].filter((x): x is string => !!x).join(' · ');
  const n = (x: number, one: string, many: string) => `${x} ${x === 1 ? one : many}`;
  return { text: where ? `Arena Commander: ${where}` : 'Arena Commander', counts: `${n(a.deaths, 'death', 'deaths')}, ${n(a.ships_lost, 'ship lost', 'ships lost')}` };
}
