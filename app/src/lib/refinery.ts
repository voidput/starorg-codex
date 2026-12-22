/**
 * Refinery orders: the player's own list of refinery work orders (station, ores, a note and when
 * the order is due), kept in localStorage. Pure: the app-level store (stores/refinery.svelte.ts)
 * reads and writes storage through `readOrders` / `writeOrders` and passes the Game.log events in.
 *
 * A Game.log "refinery work order completed" notice names a station and how many orders, never
 * which ones: `applyRefineryEvents` marks that many of the station's unfinished orders READY,
 * soonest due first, and remembers the notice so a later view of the same events does not mark
 * more. A notice older than an order cannot be about it (a log read from its start replays old
 * notices), so it is not counted for that order.
 */
import type { GameLogEvent } from './contract/telemetry';

/** The order list. */
export const ORDERS_KEY = 'starorg.refinery.orders.v1';
/** Notices already applied (see `noticeKey`). */
export const SEEN_KEY = 'starorg.refinery.seen.v1';

export const MAX_ORDERS = 100;
/** Applied notices kept (the newest). */
export const MAX_SEEN = 200;
export const MAX_HOURS = 999;
const STATION_MAX = 80;
const ORES_MAX = 200;
const NOTE_MAX = 200;

/** `pending`: the refinery is still working on it; `ready`: Game.log said so (or the player did). */
export type OrderState = 'pending' | 'ready';

export interface RefineryOrder {
  id: string;
  station: string;
  ores: string;
  note: string;
  /** When the refinery said it would be done (Unix ms). */
  readyAtMs: number;
  createdMs: number;
  state: OrderState;
}

/** What the card shows for an order now. */
export type OrderStatus = 'running' | 'due' | 'ready';

export interface OrderInput {
  station: string;
  ores: string;
  note: string;
  /** Time left as the refinery shows it. */
  hours: number;
  minutes: number;
}

const clip = (s: unknown, max: number) => (typeof s === 'string' ? s.trim().slice(0, max) : '');
const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);

/** Time left in ms from hours and minutes; null when either is not a whole number in range or both are 0. */
export function durationMs(hours: number, minutes: number): number | null {
  if (!Number.isInteger(hours) || !Number.isInteger(minutes)) return null;
  if (hours < 0 || hours > MAX_HOURS || minutes < 0 || minutes > 59) return null;
  const ms = (hours * 60 + minutes) * 60_000;
  return ms > 0 ? ms : null;
}

/** Why an input cannot be saved, or null. */
export function inputProblem(i: OrderInput): string | null {
  if (!i.station.trim()) return 'Name the station.';
  if (durationMs(i.hours, i.minutes) === null) return `Time left: whole hours (0 to ${MAX_HOURS}) and minutes (0 to 59), not both 0.`;
  return null;
}

/** A new id, unique in `list`. */
function newId(list: readonly RefineryOrder[], now: number): string {
  let n = now;
  const ids = new Set(list.map((o) => o.id));
  while (ids.has(`r${n.toString(36)}`)) n++;
  return `r${n.toString(36)}`;
}

/** The list with a new order (null when the input is not valid or the list is full). */
export function addOrder(list: readonly RefineryOrder[], i: OrderInput, now: number): RefineryOrder[] | null {
  const ms = durationMs(i.hours, i.minutes);
  if (inputProblem(i) || ms === null || list.length >= MAX_ORDERS) return null;
  const o: RefineryOrder = {
    id: newId(list, now),
    station: clip(i.station, STATION_MAX),
    ores: clip(i.ores, ORES_MAX),
    note: clip(i.note, NOTE_MAX),
    readyAtMs: now + ms,
    createdMs: now,
    state: 'pending',
  };
  return [...list, o];
}

export interface OrderEdit {
  station?: string;
  ores?: string;
  note?: string;
  /** A new time left (both or neither): the order counts down again from now. */
  hours?: number;
  minutes?: number;
}

/**
 * The list with order `id` changed (null when `id` is not there or a field is not valid). A new
 * time left restarts the countdown from `now` and makes a READY order pending again.
 */
export function editOrder(list: readonly RefineryOrder[], id: string, e: OrderEdit, now: number): RefineryOrder[] | null {
  const at = list.findIndex((o) => o.id === id);
  if (at < 0) return null;
  const o = { ...list[at] };
  if (e.station !== undefined) {
    const s = clip(e.station, STATION_MAX);
    if (!s) return null;
    o.station = s;
  }
  if (e.ores !== undefined) o.ores = clip(e.ores, ORES_MAX);
  if (e.note !== undefined) o.note = clip(e.note, NOTE_MAX);
  if (e.hours !== undefined || e.minutes !== undefined) {
    const ms = durationMs(e.hours ?? 0, e.minutes ?? 0);
    if (ms === null) return null;
    o.readyAtMs = now + ms;
    o.state = 'pending';
  }
  const next = [...list];
  next[at] = o;
  return next;
}

/** The list without order `id`. */
export const deleteOrder = (list: readonly RefineryOrder[], id: string): RefineryOrder[] => list.filter((o) => o.id !== id);

/** The list with order `id` READY (the player collected or saw it). */
export const markReady = (list: readonly RefineryOrder[], id: string): RefineryOrder[] => list.map((o) => (o.id === id ? { ...o, state: 'ready' } : o));

/** What to show for an order now. */
export function orderStatus(o: RefineryOrder, now: number): OrderStatus {
  if (o.state === 'ready') return 'ready';
  return now < o.readyAtMs ? 'running' : 'due';
}

/** Finished: READY, or its time is up. */
export const isFinished = (o: RefineryOrder, now: number) => orderStatus(o, now) !== 'running';

/** "Clear finished": the orders still running. */
export const clearFinished = (list: readonly RefineryOrder[], now: number): RefineryOrder[] => list.filter((o) => !isFinished(o, now));

/** Time left in ms (0 once due). */
export const timeLeftMs = (o: RefineryOrder, now: number) => Math.max(0, o.readyAtMs - now);

/** `2h 05m`, `12m 05s`, `45s`; `0s` once due. Days stay hours (`30h 00m`), as the refinery shows them. */
export function timeLeftText(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const two = (n: number) => String(n).padStart(2, '0');
  if (h > 0) return `${h}h ${two(m)}m`;
  if (m > 0) return `${m}m ${two(sec)}s`;
  return `${sec}s`;
}

/** Display order: READY, then due, then running soonest first; ties by creation. */
export function sortOrders(list: readonly RefineryOrder[], now: number): RefineryOrder[] {
  const rank: Record<OrderStatus, number> = { ready: 0, due: 1, running: 2 };
  return [...list].sort((a, b) => rank[orderStatus(a, now)] - rank[orderStatus(b, now)] || a.readyAtMs - b.readyAtMs || a.createdMs - b.createdMs);
}

/** Distinct station names of the list, for the station field's suggestions (first spelling kept). */
export function stationNames(list: readonly RefineryOrder[]): string[] {
  const seen = new Map<string, string>();
  for (const o of list) {
    const k = o.station.toLowerCase();
    if (!seen.has(k)) seen.set(k, o.station);
  }
  return [...seen.values()].sort((a, b) => a.localeCompare(b));
}

/** A notice's identity across views of the same log: its log time, station and count (the event's `seq` restarts with each reader). */
export const noticeKey = (t: number, station: string, count: number) => `${t}|${station.trim().toLowerCase()}|${count}`;

export interface RefineryApply {
  orders: RefineryOrder[];
  seen: string[];
  /** Orders this call marked READY. */
  marked: string[];
  /** Notices this call saw for the first time (0: `seen` is unchanged, nothing to store). */
  fresh: number;
}

/**
 * A key that changes whenever the Game.log view gains an event: its length and newest event (the
 * view keeps the newest events only, so the length alone can stay the same). '' for no events.
 */
export function eventsKey(events: readonly GameLogEvent[] | null | undefined): string {
  if (!Array.isArray(events) || !events.length) return '';
  const last = events[events.length - 1];
  return `${events.length}:${last?.seq}:${last?.t_ms}`;
}

/** An order's accessible name for its row buttons: station, ores and time left or state, so rows at one station differ. */
export function orderLabel(o: RefineryOrder, now: number): string {
  const st = orderStatus(o, now);
  const when = st === 'ready' ? 'ready' : st === 'due' ? 'time up' : `${timeLeftText(timeLeftMs(o, now))} left`;
  return [o.station, o.ores, when].filter(Boolean).join(', ');
}

/**
 * Apply Game.log refinery notices: each one not seen before marks its station's `count` soonest
 * unfinished orders READY (station matched case-insensitively; only orders created before the
 * notice). A notice without a log time is skipped. `seen` is the list of applied notice keys.
 */
export function applyRefineryEvents(list: readonly RefineryOrder[], events: readonly GameLogEvent[] | null | undefined, seen: readonly string[]): RefineryApply {
  let orders = [...list];
  const known = new Set(seen);
  const added: string[] = [];
  const marked: string[] = [];
  if (!Array.isArray(events)) return { orders, seen: [...seen], marked, fresh: 0 };
  for (const e of events) {
    const d = e?.data;
    if (e?.kind !== 'refinery_done' || d?.type !== 'refinery_done' || !finite(e.t_ms)) continue;
    const station = typeof d.station === 'string' ? d.station.trim().toLowerCase() : '';
    const count = finite(d.count) && d.count > 0 ? Math.floor(d.count) : 0;
    if (!station || !count) continue;
    const key = noticeKey(e.t_ms, station, count);
    if (known.has(key)) continue;
    known.add(key);
    added.push(key);
    const t = e.t_ms;
    const hits = orders
      .filter((o) => o.state !== 'ready' && o.station.toLowerCase() === station && o.createdMs <= t)
      .sort((a, b) => a.readyAtMs - b.readyAtMs || a.createdMs - b.createdMs)
      .slice(0, count)
      .map((o) => o.id);
    if (!hits.length) continue;
    const ids = new Set(hits);
    orders = orders.map((o) => (ids.has(o.id) ? { ...o, state: 'ready' } : o));
    marked.push(...hits);
  }
  return { orders, seen: added.length ? [...seen, ...added].slice(-MAX_SEEN) : [...seen], marked, fresh: added.length };
}

/** One stored order, or null when it is not one. */
function parseOrder(v: unknown): RefineryOrder | null {
  if (!v || typeof v !== 'object') return null;
  const r = v as Record<string, unknown>;
  const id = clip(r.id, 40);
  const station = clip(r.station, STATION_MAX);
  if (!id || !station || !finite(r.readyAtMs) || !finite(r.createdMs)) return null;
  return {
    id,
    station,
    ores: clip(r.ores, ORES_MAX),
    note: clip(r.note, NOTE_MAX),
    readyAtMs: r.readyAtMs,
    createdMs: r.createdMs,
    state: r.state === 'ready' ? 'ready' : 'pending',
  };
}

/** A stored order list; anything malformed is dropped (a broken whole reads as no orders). */
export function parseOrders(raw: string | null): RefineryOrder[] {
  if (!raw) return [];
  try {
    const v: unknown = JSON.parse(raw);
    if (!Array.isArray(v)) return [];
    const out: RefineryOrder[] = [];
    const ids = new Set<string>();
    for (const x of v) {
      const o = parseOrder(x);
      if (o && !ids.has(o.id)) {
        ids.add(o.id);
        out.push(o);
      }
    }
    return out.slice(0, MAX_ORDERS);
  } catch {
    return [];
  }
}

/** A stored notice list; anything malformed reads as none seen. */
export function parseSeen(raw: string | null): string[] {
  if (!raw) return [];
  try {
    const v: unknown = JSON.parse(raw);
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && x.length <= 200).slice(-MAX_SEEN) : [];
  } catch {
    return [];
  }
}

function read<T>(key: string, parse: (raw: string | null) => T, empty: T): T {
  try {
    return parse(localStorage.getItem(key));
  } catch {
    return empty;
  }
}
function write(key: string, list: readonly unknown[]): void {
  try {
    if (list.length) localStorage.setItem(key, JSON.stringify(list));
    else localStorage.removeItem(key);
  } catch {
    /* storage blocked or full: the list lasts for this session only */
  }
}

/** Read the orders, tolerating blocked storage. */
export const readOrders = (): RefineryOrder[] => read(ORDERS_KEY, parseOrders, []);
/** Write the orders (empty removes the key), tolerating blocked storage. */
export const writeOrders = (list: readonly RefineryOrder[]) => write(ORDERS_KEY, list);
/** Read the applied notices, tolerating blocked storage. */
export const readSeen = (): string[] => read(SEEN_KEY, parseSeen, []);
/** Write the applied notices, tolerating blocked storage. */
export const writeSeen = (list: readonly string[]) => write(SEEN_KEY, list);
