// Live telemetry -> Session (docs/plans/specs/telemetry-xeon-port.md, package C): the session
// card's texts, the server card's values (the frame's debug values, this shard's visits) and
// the timeline's two views. Pure: no clock, no store; missing values read "unknown", never 0.
import type { CvarState, GameLogEvent, GameLogSession, GameLogView, MissionsView, ServerNet, SessionSummary, TelemetryPerf, TelemetryStint, TimelineEntry, TimelineKind } from './contract/telemetry';
import type { StatusTone } from './format';
import { auec } from './missions.ts';
import { durationText, eventLabel, eventTone, recentEvents } from './telemetry.ts';

/** What a missing value reads (never 0). */
export const UNKNOWN = 'unknown';

/** Label and tone of each timeline kind (colour is never the only signal: the label says it). */
export const TIMELINE_VIEW: Record<TimelineKind, { label: string; tone: StatusTone }> = {
  join: { label: 'Joined', tone: 'info' },
  shard: { label: 'Shard', tone: 'info' },
  accept: { label: 'Accepted', tone: 'info' },
  end: { label: 'Ended', tone: 'success' },
  income: { label: 'Income', tone: 'success' },
  spend: { label: 'Spent', tone: 'muted' },
  disconnect: { label: 'Dropped', tone: 'destructive' },
  blueprint: { label: 'Blueprint', tone: 'info' },
  death: { label: 'Death', tone: 'warning' },
  ship: { label: 'Ship', tone: 'warning' },
  arena: { label: 'Arena', tone: 'info' },
  refinery: { label: 'Refinery', tone: 'success' },
};

/** One labelled value of a card. `note`: a short word beside it ("partial", "estimate"); `sub`: a second line (the blueprint names). */
export interface CardItem {
  id: string;
  label: string;
  text: string;
  note: string | null;
  sub?: string;
}

/** "3 of 5" done of accepted; without an accept, the done count alone. */
function doneOf(done: number, accepted: number): string {
  return accepted > 0 ? `${done} of ${accepted}` : String(done);
}

/**
 * The session card: played, net, earned, spent, per hour, missions done of accepted, mission
 * income, shards, disconnects, deaths, blueprints, ships lost and disabled. Money is "unknown"
 * until the live stream gave a wallet change; the per hour rate from 15 minutes of play.
 */
export function sessionItems(v: Pick<MissionsView, 'summary' | 'wallet' | 'session'> | null | undefined): CardItem[] {
  if (!v) return [];
  const s = v.summary;
  const w = v.wallet;
  const c = v.session.counts;
  const money = (n: number | null, sign = false) => (n === null ? UNKNOWN : auec(n, sign));
  const partial = w.partial && w.net !== null ? 'partial' : null;
  const rate = s.rate_h === null ? (s.play_s !== null && s.play_s < 900 && w.net !== null ? 'after 15 min' : UNKNOWN) : `${auec(s.rate_h, true)} an hour`;
  return [
    { id: 'played', label: 'Played', text: s.play_s === null ? UNKNOWN : durationText(s.play_s), note: null },
    { id: 'net', label: 'Net', text: money(w.net, true), note: partial },
    { id: 'earned', label: 'Earned', text: money(w.income), note: partial },
    { id: 'spent', label: 'Spent', text: money(w.spent), note: partial },
    { id: 'rate', label: 'Per hour', text: rate, note: s.rate_h !== null ? partial : null },
    { id: 'missions', label: 'Missions done', text: doneOf(c.complete, c.accepted), note: null },
    { id: 'income', label: 'From contracts', text: w.mission_income === null ? UNKNOWN : `about ${auec(w.mission_income)}`, note: w.mission_income === null ? null : 'estimate' },
    { id: 'shards', label: 'Shards', text: String(s.shards), note: null },
    { id: 'disconnects', label: 'Dropped', text: String(s.disconnects), note: null },
    { id: 'deaths', label: 'Deaths', text: String(s.deaths), note: null },
    { id: 'blueprints', label: 'Blueprints', text: String(s.blueprints), note: null, ...(s.blueprint_names.length ? { sub: s.blueprint_names.join(', ') } : {}) },
    { id: 'ships', label: 'Ships lost / disabled', text: `${s.ships_lost} / ${s.ships_disabled}`, note: null },
  ];
}

/** `48 ms`, `0.2%`, `28.5 fps`: the frame's debug values, each only when present. */
export function netItems(net: ServerNet | null | undefined): CardItem[] {
  if (!net) return [];
  const out: CardItem[] = [];
  const n1 = (x: number) => (Math.round(x * 10) / 10).toString();
  if (net.ping_ms !== null) out.push({ id: 'ping', label: 'Ping', text: `${Math.round(net.ping_ms)} ms`, note: null });
  if (net.packet_loss_pct !== null) out.push({ id: 'loss', label: 'Packet loss', text: `${n1(net.packet_loss_pct)}%`, note: null });
  if (net.server_fps !== null) out.push({ id: 'fps', label: 'Server', text: `${n1(net.server_fps)} fps`, note: null });
  return out;
}

/** How long the last frame's `game.debug` values stay shown after it (the game may send the block on some frames only). */
export const PERF_HOLD_MS = 30_000;

/**
 * This PC's game from the frame's `game.debug` (the displayinfo line): fps, frame time, GPU
 * time, each only when present (never 0), and the shard only when Game.log names none (its
 * shard wins: `logShard`). `fps` is the player's own frame rate, never the server's.
 */
export function perfItems(perf: TelemetryPerf | null | undefined, logShard: string | null | undefined): CardItem[] {
  if (!perf) return [];
  const n1 = (x: number) => (Math.round(x * 10) / 10).toString();
  const out: CardItem[] = [];
  if (perf.fps !== null) out.push({ id: 'fps', label: 'Your fps', text: `${perf.fps < 1 ? n1(perf.fps) : Math.round(perf.fps)} fps`, note: null });
  if (perf.frame_time_ms !== null) out.push({ id: 'frame', label: 'Frame time', text: `${n1(perf.frame_time_ms)} ms`, note: null });
  if (perf.gpu_ms !== null) out.push({ id: 'gpu', label: 'GPU time', text: `${n1(perf.gpu_ms)} ms`, note: null });
  if (!logShard && perf.shard_short !== null) out.push({ id: 'shard', label: 'Shard', text: perf.shard_short, note: null });
  return out;
}

/**
 * The note in place of the values when frames come but carry no `game.debug`: null when there
 * are values, no frames, or the user set the line to another value on purpose.
 */
export function perfMissingNote(hasPerf: boolean, framesComing: boolean, line: CvarState | null | undefined): string | null {
  if (hasPerf || !framesComing || line === 'other' || line === null || line === undefined) return null;
  return line === 'set' ? 'Your fps and frame time show after the next game start (the game reads the displayinfo line in USER.cfg at start).' : 'Your fps and frame time need the displayinfo line in USER.cfg: add it in Settings, then restart the game.';
}

/**
 * Whether the Now tab shows the compact "This PC" line: only when the Server card (which
 * carries the same values) is not on the page (Game.log events or Missions off), and only
 * with something to say (values or the missing note).
 */
export function perfLineShown(serverCard: boolean, items: number, note: string | null | undefined): boolean {
  return !serverCard && (items > 0 || !!note);
}

/** The heading over the debug values: they are not confirmed against a real frame yet. */
export const NET_NOTE = "From the game's debug values, not yet confirmed";

/** Visit N to this shard, when you were last here, and whether it is the same server. */
export interface ShardVisits {
  /** 1 on a first visit. */
  visit: number;
  /** When the last earlier stay on this shard ended (or began); null on a first visit. */
  lastHereMs: number | null;
  /** `same` / `replaced` from the instance hashes of this and the last earlier stay; null when either has none. */
  instance: 'same' | 'replaced' | null;
}

/**
 * Over the saved stints (newest first or any order) and the stint you are on: earlier stays of
 * the same shard id. Only with an instance on both this stay and the last earlier one does it
 * say "same" or "replaced"; with none nothing is said.
 */
export function shardVisits(items: readonly TelemetryStint[] | null | undefined, current: TelemetryStint | null | undefined): ShardVisits | null {
  if (!current) return null;
  const earlier = (Array.isArray(items) ? items : []).filter((s) => s.shard === current.shard && s.joined_ms < current.joined_ms);
  if (earlier.length === 0) return { visit: 1, lastHereMs: null, instance: null };
  const last = earlier.reduce((a, b) => (b.joined_ms > a.joined_ms ? b : a));
  const a = current.instance ?? null;
  const b = last.instance ?? null;
  return { visit: earlier.length + 1, lastHereMs: last.left_ms ?? last.joined_ms, instance: a && b ? (a === b ? 'same' : 'replaced') : null };
}

/** "Visit 3 · last here 2 h 05 min ago · Same server as 2 h 05 min ago", in parts. */
export function shardVisitText(v: ShardVisits | null, now: number): { visit: string; last: string | null; instance: string | null } | null {
  if (!v) return null;
  const ago = v.lastHereMs === null ? null : `${agoText(now - v.lastHereMs)} ago`;
  return {
    visit: v.visit === 1 ? 'First visit' : `Visit ${v.visit}`,
    last: ago ? `last here ${ago}` : null,
    instance: v.instance === 'same' && ago ? `Same server as ${ago}` : v.instance === 'replaced' ? 'Replaced since your last visit' : null,
  };
}

/** `2 h 05 min`, `12 min`, `40 s`. */
export function agoText(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')} min`;
}

/** The last disconnect in words: code, reason, whose doing, how long that connection was up and when. */
export function lastDisconnect(s: Pick<GameLogSession, 'disconnects' | 'last_disconnect_reason' | 'last_disconnect_cause' | 'last_disconnect_expected' | 'last_disconnect_uptime_s' | 'last_disconnect_at_ms'> | null | undefined, now: number): string | null {
  if (!s || s.disconnects === 0) return null;
  const who = s.last_disconnect_expected === null ? null : s.last_disconnect_expected ? 'your own exit' : 'dropped';
  const parts = [
    who,
    s.last_disconnect_reason ?? null,
    s.last_disconnect_cause !== null ? `code ${s.last_disconnect_cause}` : null,
    s.last_disconnect_uptime_s !== null ? `connected for ${durationText(s.last_disconnect_uptime_s)}` : null,
    s.last_disconnect_at_ms !== null ? `${agoText(now - s.last_disconnect_at_ms)} ago` : null,
  ].filter((x): x is string => !!x);
  return parts.join(' · ');
}

/** The timeline's switch: the session's highlights, or every Game.log event. */
export type TimelineMode = 'highlights' | 'all';
export const TIMELINE_MODES: readonly { id: TimelineMode; label: string }[] = [
  { id: 'highlights', label: 'Highlights' },
  { id: 'all', label: 'All log events' },
];

/** One row of the timeline, whichever view. */
export interface TimelineRow {
  key: string;
  t_ms: number | null;
  label: string;
  tone: StatusTone;
  text: string;
  /** Income and spend only, signed (spend below 0). */
  auec: number | null;
}

/**
 * The rows of the chosen view, newest first. `highlights`: the session timeline (needs
 * Missions; empty without it). `all`: the Game.log events, with the quantum route's age on a
 * route event (`qt.since_ms`).
 */
export function timelineRows(mode: TimelineMode, summary: Pick<SessionSummary, 'timeline'> | null | undefined, log: GameLogView | null | undefined, max = 100): TimelineRow[] {
  if (mode === 'highlights') {
    const t: readonly TimelineEntry[] = Array.isArray(summary?.timeline) ? summary.timeline : [];
    return t.slice(0, max).map((e, i) => ({ key: `h${i}-${e.t_ms ?? 'x'}`, t_ms: e.t_ms, label: TIMELINE_VIEW[e.kind].label, tone: TIMELINE_VIEW[e.kind].tone, text: e.text, auec: e.auec === null ? null : e.kind === 'spend' ? -Math.abs(e.auec) : e.auec }));
  }
  const routeSince = log?.signals?.qt?.state === 'routed' ? (log.signals.qt.since_ms ?? null) : null;
  return recentEvents(log ?? null, max).map((e: GameLogEvent) => ({
    key: `e${e.seq}`,
    t_ms: e.t_ms,
    label: eventLabel(e.kind),
    tone: eventTone(e.kind),
    text: e.kind === 'qt_route' && routeSince !== null && e.t_ms === routeSince && log?.last_line_ms ? `${e.detail} (route ${agoText(log.last_line_ms - routeSince)} old)` : e.detail,
    auec: null,
  }));
}

/** Where the arena match is: "Free Flight · Jericho Station", or "Arena Commander". */
export function arenaText(a: SessionSummary['arena']): string | null {
  if (!a) return null;
  return [a.mode, a.map].filter((x): x is string => !!x).join(' · ') || 'Arena Commander';
}
