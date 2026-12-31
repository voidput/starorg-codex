/**
 * Words and times for Navigation (the plugin Navigation; components/screens/NavScreen.svelte). Rust
 * works out each place's next sunrise and sunset; the page only counts down to them, so nothing is
 * asked again while it is open.
 */
import type { NavDaylight, NavDest, NavLive, NavRow } from './contract/nav';
import { span } from './spans.ts';
export { span } from './spans.ts';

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

/** The page's words for the live guidance; what to do at each step is `stepWords` of lib/designer/nav.ts. */
export const GUIDE = {
  pick: 'Press Go on a place below, or open a place link.',
  jump: 'You jumped, so the last position no longer counts.',
  respawn: 'You woke up somewhere else, so the last position no longer counts.',
  nowhere: 'The last /showlocation line was not near a planet or moon this app knows.',
  telemetry: 'With Live telemetry on you also get the turn, the time to arrive, and an estimate between two readings, marked “≈”. Without it a line guides you for one minute.',
  here: 'Stand at the place, type /showlocation, then press I am here (without Live telemetry, within a minute). That corrects how far the planet has turned, on this PC only.',
  clipboard: {
    off: 'Paste the line into the search box, or let the app pick it up by itself.',
    waiting: 'The app picks up /showlocation by itself once the game runs.',
    reading: 'The app picks up /showlocation by itself. Other text you copy is dropped at once.',
    missing: 'This desktop has no tool to read the clipboard (wl-clipboard, xclip or xsel). Paste the line into the search box.',
  },
} as const;

/**
 * The place guidance ended at by itself, for "I am here" on the spot: the answer has only its name
 * (`arrived`), so it is the last destination seen (`last`). Null when that was another place.
 */
export const arrivedPlace = (v: Pick<NavLive, 'dest' | 'arrived'>, last: NavDest | null): NavDest | null => (!v.dest && v.arrived && last?.name === v.arrived ? last : null);

/** "Read 20 s ago", and what the position is worth now. */
export function fixText(fixMs: number, quality: 'fix' | 'estimate' | 'poor', now: number): string {
  const s = Math.max(0, Math.floor((now - fixMs) / 1000));
  const age = s < 60 ? `${s} s` : span(s * 1000);
  return `Position read ${age} ago${quality === 'fix' ? '' : quality === 'estimate' ? ', worked out since from your heading and speed' : ', too old to follow'}`;
}

/** "0.14° further round": a correction of a body's turn. */
export const correctionText = (deg: number): string => `${Math.abs(deg).toFixed(2)}° ${deg < 0 ? 'back' : 'further round'}`;
