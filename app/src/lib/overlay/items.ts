/**
 * What the overlay widgets show, from the projected values only (docs/plans/specs/obs-overlay.md,
 * "UI per widget"). Same low marks and formats as the glance bar (lib/telemetry.ts), with G and
 * hydrogen added. Never the wallet balance: the projection has none.
 */
import { auec, objectivesText } from '../missions.ts';
import { barWidth, clockText, durationText, fixed, isLow, pct } from '../telemetry.ts';
import type { BarData, MissionData, SessionData } from './types';

/** A part of the ship bar placed alone (the `shields`, `hull-fuel` and `speed` presets). */
export type BarPart = 'all' | 'shields' | 'hull_fuel' | 'speed';
const PART_IDS: Record<Exclude<BarPart, 'all'>, readonly string[]> = {
  shields: ['shield'],
  hull_fuel: ['hull', 'hydrogen', 'quantum_fuel'],
  speed: ['speed', 'g', 'qt'],
};

export { barWidth };

/** Low marks (as the glance bar's: lib/telemetry.ts gauge table). Health is 0..1 here. */
export const LOW = { hull: 0.3, shield: 0.1, hydrogen: 0.15, quantum_fuel: 0.15, health: 0.3, oxygen: 0.2 } as const;

export interface OverlayItem {
  id: string;
  label: string;
  text: string;
  /** 0..1 for a bar under the value; null: no bar. */
  bar: number | null;
  low: boolean;
}

const gauge = (id: keyof typeof LOW, label: string, v: number | null): OverlayItem => ({ id, label, text: isLow(v, LOW[id]) ? `${pct(v)} LOW` : pct(v), bar: v, low: isLow(v, LOW[id]) });
const unknown = (id: string, label: string): OverlayItem => ({ id, label, text: 'unknown', bar: null, low: false });

/**
 * The bar's items: in a ship, speed, G, hull, shields, H2, QT fuel (and QT time to arrival while
 * travelling); on foot with `foot` shown, health and oxygen; otherwise none (the widget hides).
 * A `part` keeps only its own items (and draws nothing on foot).
 */
export function overlayBarItems(b: BarData | null, showFoot: boolean, part: BarPart = 'all'): OverlayItem[] {
  if (part !== 'all') {
    const keep = PART_IDS[part];
    return b?.mode === 'ship' ? overlayBarItems(b, false).filter((i) => keep.includes(i.id)) : [];
  }
  if (!b) return [];
  if (b.mode === 'ship') {
    const items: OverlayItem[] = [
      { id: 'speed', label: 'Speed', text: fixed(b.speed, 0, 'm/s'), bar: null, low: false },
      { id: 'g', label: 'G', text: fixed(b.g, 1), bar: null, low: false },
      gauge('hull', 'Hull', b.hull),
      gauge('shield', 'Shields', b.shield),
      b.seat_pilot ? gauge('hydrogen', 'H2', b.hydrogen) : unknown('hydrogen', 'H2'),
      b.seat_pilot ? gauge('quantum_fuel', 'QT fuel', b.quantum_fuel) : unknown('quantum_fuel', 'QT fuel'),
    ];
    if (b.qt_state === 'traveling') items.push({ id: 'qt', label: 'QT', text: b.qt_eta_s === null ? 'traveling' : clockText(b.qt_eta_s * 1000), bar: null, low: false });
    return items;
  }
  if (b.mode === 'foot' && showFoot) return [gauge('health', 'Health', b.health), gauge('oxygen', 'Oxygen', b.oxygen)];
  return [];
}

/** The bar's title: the ship name (its switch on), else the class from game data; never a raw name. */
export function overlayBarTitle(b: BarData | null): string | null {
  if (!b || b.mode !== 'ship') return null;
  return b.ship_name ?? b.class ?? null;
}

/** Extra lines the privacy switches allow (place, QT destination, CrimeStat). */
export function overlayBarExtras(b: BarData | null): string[] {
  if (!b) return [];
  const out: string[] = [];
  if (b.place) out.push(b.place);
  if (b.qt_destination && b.qt_state === 'traveling') out.push(`QT to ${b.qt_destination}`);
  if (b.crime_stat !== undefined && b.crime_stat > 0) out.push(`CrimeStat ${b.crime_stat}`);
  return out;
}

/** Pinned item ids of the session widget, in order. */
export const SESSION_IDS = ['played', 'deaths', 'ships_lost', 'kills', 'earned', 'net', 'missions_done'] as const;

const count = (n: number | null | undefined) => (n === null || n === undefined ? 'unknown' : n.toLocaleString('en-US'));

/** Session stats: missing values read "unknown", never 0; Kills only when served; no wallet. */
export function overlaySessionItems(s: SessionData | null): OverlayItem[] {
  if (!s) return [];
  const row = (id: string, label: string, text: string, low = false): OverlayItem => ({ id, label, text, bar: null, low });
  const out: OverlayItem[] = [row('played', 'Played', s.played_s === null ? 'unknown' : durationText(s.played_s)), row('deaths', 'Deaths', count(s.deaths)), row('ships_lost', 'Ships lost', count(s.ships_lost))];
  if (s.kills !== undefined) out.push(row('kills', 'Kills', count(s.kills)));
  if ('earned' in s) out.push(row('earned', 'Earned', s.earned === null || s.earned === undefined ? 'unknown' : auec(s.earned)));
  if ('net' in s) out.push(row('net', 'Net', s.net === null || s.net === undefined ? 'unknown' : auec(s.net, true), (s.net ?? 0) < 0));
  out.push(row('missions_done', 'Missions done', count(s.missions_done)));
  return out;
}

/** `mm:ss` (or `h:mm:ss`) left until `endsAt`, `0:00` once past; null without an end. */
export function timeLeft(endsAt: number | undefined, now: number): string | null {
  if (endsAt === undefined) return null;
  return clockText(Math.max(0, endsAt - now));
}

/** The mission tracker's lines; null: nothing tracked. */
export function overlayMissionView(m: MissionData | null, now: number): { title: string; objective: string | null; progress: string | null; left: string | null; rewards: string | null } | null {
  if (!m || !m.tracked) return null;
  const parts: string[] = [];
  if (m.reward_auec !== undefined) parts.push(auec(m.reward_auec));
  if (m.blueprint_count !== undefined && m.blueprint_count > 0) parts.push(`${m.blueprint_count} blueprint${m.blueprint_count === 1 ? '' : 's'}`);
  const objectives = objectivesText(m.done ?? null, m.total ?? null);
  return {
    title: m.title ?? 'Contract',
    objective: m.objective ?? null,
    progress: objectives ? `${m.done} / ${m.total}` : null,
    left: timeLeft(m.ends_at_ms, now),
    rewards: parts.length ? parts.join(' · ') : null,
  };
}
