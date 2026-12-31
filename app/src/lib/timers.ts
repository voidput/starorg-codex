/**
 * The Timers page's words and sums (TimersScreen.svelte), pure so node tests load them. The
 * moments come from Rust (contract/timers.rs); here: how long is left, how a timer reads now and
 * where the hangar timing comes from.
 */
import type { CountdownView, HangarTiming, TimersView } from './contract/timers';
import { clockLeft } from './spans.ts';
export { clockLeft } from './spans.ts';

const S = 1000;

const MIN = 60 * S;
const H = 60 * MIN;

/** How long ago, in words: `just now`, `12 min ago`, `3 h 5 min ago`, `2 days ago`. */
export function agoText(ms: number): string {
  if (ms < MIN) return 'just now';
  if (ms < H) return `${Math.floor(ms / MIN)} min ago`;
  if (ms < 24 * H) {
    const m = Math.floor((ms % H) / MIN);
    return `${Math.floor(ms / H)} h${m ? ` ${m} min` : ''} ago`;
  }
  const d = Math.floor(ms / (24 * H));
  return d === 1 ? '1 day ago' : `${d} days ago`;
}

/** The hangars in one line: `Open: the doors close in 41:07`. */
export function hangarLine(v: TimersView, now: number): string {
  const left = clockLeft(v.hangar.changes_at_ms - now);
  return v.hangar.open ? `Open: the doors close in ${left}` : `Closed: the doors open in ${left}`;
}

/** The next light change after `now`, or null. */
export function nextLight(v: TimersView, now: number): number | null {
  const at = v.hangar.light_changes_at_ms.filter((t) => t > now);
  return at.length ? Math.min(...at) : null;
}

/** A signed offset: `+30 s`, `-1 h 2 min 5 s`. */
export function offsetText(s: number): string {
  const sign = s < 0 ? '-' : '+';
  let a = Math.abs(s);
  const h = Math.floor(a / 3600);
  a %= 3600;
  const m = Math.floor(a / 60);
  const parts = [h ? `${h} h` : '', m ? `${m} min` : '', a % 60 || (!h && !m) ? `${a % 60} s` : ''].filter(Boolean);
  return `${sign}${parts.join(' ')}`;
}

/**
 * Where the hangar timing comes from and how old it is: a server restart can shift the cycle, so
 * the page always says so (spec 1, "Correction").
 */
export function timingText(t: HangarTiming, now: number): string {
  const read = new Date(t.values_ms).toISOString().slice(0, 10);
  const built = `the values built into this version (patch ${t.patch}, read ${read})`;
  if (t.source === 'built_in' || t.set_at_ms === null) return `From ${built}.`;
  const ago = agoText(now - t.set_at_ms);
  const what = t.source === 'just_opened' ? 'you said the doors just opened' : t.source === 'just_closed' ? 'you said the doors just closed' : `you set an offset of ${offsetText(t.offset_s)}`;
  return `Corrected by hand ${ago}: ${what}. Based on ${built}.`;
}

export type CountdownState = 'idle' | 'running' | 'done';

export function countdownState(c: CountdownView, now: number): CountdownState {
  return c.ends_at_ms === null ? 'idle' : c.ends_at_ms > now ? 'running' : 'done';
}

/** A countdown's state in words: `25:12 left`, `Ready`, `Imploded`, `30 min`. */
export function countdownText(c: CountdownView, now: number): string {
  const s = countdownState(c, now);
  if (s === 'running') return `${clockLeft(c.ends_at_ms! - now)} left`;
  if (s === 'done') return c.implodes ? 'Imploded' : 'Ready';
  return c.minutes >= 60 && c.minutes % 60 === 0 ? `${c.minutes / 60} h` : `${c.minutes} min`;
}

/** The vault door in one line, or null before it was seen opening. */
export function vaultLine(v: TimersView, now: number): string | null {
  const { open, changes_at_ms } = v.vault;
  if (open === null || changes_at_ms === null) return null;
  const left = clockLeft(changes_at_ms - now);
  return open ? `Open: closes in ${left}` : `Closed: opens in ${left}`;
}

/** How long until the page asks again after a read that failed. */
export const RETRY_MS = 5000;
/** How long until the page asks again: when the answer runs out (`at`), or soon after a failed read. Null: nothing to wait for. */
export function askAgainIn(at: number | null, now: number, failed: boolean): number | null {
  if (failed) return RETRY_MS;
  return at === null ? null : Math.max(250, at - now + 50);
}

/** Seconds typed by the player (`-90`, `+30`, `45`), within ±`max`; null when it is not one. */
export function parseOffset(raw: string, max: number): number | null {
  const t = raw.trim();
  if (!/^[+-]?\d{1,5}$/.test(t)) return null;
  const n = Number(t);
  return Math.abs(n) <= max ? n : null;
}

/** Whole minutes typed by the player, within `min`..`max`; null when it is not one. */
export function parseMinutes(raw: string, min: number, max: number): number | null {
  const t = raw.trim();
  if (!/^\d{1,4}$/.test(t)) return null;
  const n = Number(t);
  return n >= min && n <= max ? n : null;
}

/** Half a cycle, in seconds: the largest offset (starorg_core::timers::MAX_OFFSET_S). */
export const MAX_OFFSET_S = (65 * 60 + 120 * 60) / 2;

/** The longest countdown of the player's own, minutes (starorg_core::timers::MAX_MINUTES). */
export const MAX_MINUTES = 600;
/** How early the hangar's warnings may come, minutes (OPENING_LEAD_MAX, CLOSING_LEAD_MAX). */
export const OPENING_LEAD_MAX = 60;
export const CLOSING_LEAD_MAX = 30;

/** The words of each timer's alert switch. */
export const TIMER_SWITCHES = [
  { key: 'hangar', label: 'Executive hangars', hint: 'Before the doors open, when they open, a warning to leave before they close, and when they close.' },
  { key: 'zone', label: 'Countdowns', hint: 'Three minutes before a countdown ends, and when it ends.' },
  { key: 'vault', label: 'Vault door', hint: 'Each time the vault door opens again, once you have started it.' },
] as const;
