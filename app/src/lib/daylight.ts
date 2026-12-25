/**
 * Words and times for Navigation (the plugin Navigation; components/screens/NavScreen.svelte). Rust
 * works out each place's next sunrise and sunset; the page only counts down to them, so nothing is
 * asked again while it is open.
 */
import type { NavDaylight, NavRow } from './contract/nav';

export const TEXT = {
  about: 'Which places are in light now, how long it lasts, and when night ends.',
  worked: 'Worked out from the game’s data for a level horizon. Hills and height shift it, and no sunrise or sunset has been timed in the game yet, so take every time as “about”.',
  off: 'Where it is day or night shows here while it is on.',
  stale: 'The ground turns under a position in space, so paste /showlocation right after you type it: on Nyx I a minute late puts you up to 45 km off.',
  none: 'Nothing matches. Try fewer letters, or another kind of place.',
} as const;

/** A row at one moment. */
export interface Spot extends NavRow {
  /** Milliseconds until the light changes; null where it never does. */
  left: number | null;
  /** When that is. */
  at: number | null;
  /** Lit stretches of the next day, as shares of it. */
  lit: [number, number][];
}

/** The first `t + n days` after `now`. */
const next = (t: number, now: number, day: number): number => now + (((((t - now) % day) + day) % day) || day);

export function spotAt(r: NavRow, now: number, day: number): Spot {
  if (r.rise_ms === null || r.set_ms === null || day <= 0) return { ...r, left: null, at: null, lit: r.light ? [[0, 1]] : [] };
  const rise = next(r.rise_ms, now, day);
  const set = next(r.set_ms, now, day);
  const light = set < rise;
  const at = Math.min(rise, set);
  const share = (t: number) => (t - now) / day;
  return { ...r, light, at, left: at - now, rise_ms: rise, set_ms: set, lit: light ? [[0, share(set)], [share(rise), 1]] : [[share(rise), share(set)]] };
}

/** In light, the most left on top; then dark, the first to get light on top. */
export function groups(v: NavDaylight | null, now: number): { light: Spot[]; dark: Spot[] } {
  const all = Array.isArray(v?.rows) ? v.rows.map((r) => spotAt(r, now, v.day_ms)) : [];
  const far = (s: Spot) => s.left ?? Number.MAX_SAFE_INTEGER;
  return {
    light: all.filter((s) => s.light).sort((a, b) => far(b) - far(a) || a.name.localeCompare(b.name)),
    dark: all.filter((s) => !s.light).sort((a, b) => far(a) - far(b) || a.name.localeCompare(b.name)),
  };
}

/** "under 1 min", "36 min", "2 h 5 min": rounded down, so there is never less than it says. */
export function span(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return 'under 1 min';
  if (min < 60) return `${min} min`;
  return min % 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${min / 60} h`;
}

export const leftText = (s: Spot): string => (s.left === null ? (s.light ? 'Always light' : 'Always dark') : s.light ? `${span(s.left)} of light left` : `Light in ${span(s.left)}`);

export const clock = (ms: number): string => new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });

export const changeText = (s: Spot): string => (s.at === null ? '' : `${s.light ? 'Sunset' : 'Sunrise'} ${clock(s.at)}`);

/** Local time on a 24-hour face at `now`, from the answer's own moment. */
export function localTime(r: NavRow, atMs: number, now: number, day: number): string {
  const h = day > 0 ? (((r.local_hours + ((now - atMs) / day) * 24) % 24) + 24) % 24 : r.local_hours;
  const min = Math.floor(h * 60) % 1440;
  return `${String(Math.floor(min / 60)).padStart(2, '0')}:${String(min % 60).padStart(2, '0')}`;
}

/** Full and half hours of the clock within the next day (full ones only when it is long). */
export function ticks(now: number, day: number): { share: number; label: string }[] {
  const step = day > 6 * 3_600_000 ? 7_200_000 : day > 3.5 * 3_600_000 ? 3_600_000 : 1_800_000;
  const out: { share: number; label: string }[] = [];
  for (let t = Math.ceil(now / step) * step; t < now + day; t += step) {
    const share = (t - now) / day;
    if (share > 0.04 && share < 0.96) out.push({ share, label: clock(t) });
  }
  return out;
}

/** The region's land with a capital: "Desert". */
export const sortText = (s: string): string => s.charAt(0).toUpperCase() + s.slice(1);

/** The box takes a place link or a `/showlocation` line as well as a search. */
export const isPaste = (s: string): boolean => /^\s*starorg-codex:/i.test(s) || /x:\s*-?\d.*y:\s*-?\d.*z:\s*-?\d/i.test(s);

/** "850 m", "4.2 km", "1,240 km". */
export const metres = (m: number): string => (m < 1000 ? `${Math.round(m)} m` : m < 100_000 ? `${(m / 1000).toFixed(1)} km` : `${Math.round(m / 1000).toLocaleString('en-US')} km`);

/** "bearing 074 (east)". */
export function bearingText(deg: number | null): string {
  if (deg === null) return '';
  const names = ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west'];
  return `bearing ${String(Math.round(deg) % 360).padStart(3, '0')} (${names[Math.round(deg / 45) % 8]})`;
}
