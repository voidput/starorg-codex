/**
 * Lengths of time in words, apart from the lists that use them (daylight.ts, timers.ts), for the
 * panel parts. Pure.
 */
/** "under 1 min", "36 min", "2 h 5 min": rounded down, so there is never less than it says. */
export function span(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 1) return 'under 1 min';
  if (min < 60) return `${min} min`;
  return min % 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${min / 60} h`;
}

/** Time left as a clock: `1:04:09`, `4:09`, `0:00`; rounded up to the whole second. */
export function clockLeft(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`;
}
