/**
 * Injuries from Game.log (crates/starorg-telemetry/src/gamelog/injuries.rs): the HUD's injury
 * notices, one per body part, worst first. Last reported, not a live reading: the game writes no
 * line when an injury is treated (after 4.10.197), and not every build writes the notice at all,
 * so a row carries its age and the Rust side drops it 30 minutes after its notice.
 */
import type { GameLogInjury } from '@/lib/contract/telemetry';

/** `danger` for severe, `warn` for moderate or a word the app does not know, none for minor. */
export type InjuryTone = 'danger' | 'warn' | null;

const SHORT: Readonly<Record<string, string>> = {
  head: 'HEAD',
  torso: 'TORSO',
  left_arm: 'L ARM',
  right_arm: 'R ARM',
  left_leg: 'L LEG',
  right_leg: 'R LEG',
};

const RANK: Readonly<Record<string, number>> = { severe: 3, moderate: 2, other: 1, minor: 0 };

export function injuryTone(severity: string): InjuryTone {
  if (severity === 'severe') return 'danger';
  if (severity === 'moderate' || severity === 'other') return 'warn';
  return null;
}

/** `TORSO T1`; a part the app does not know in the notice's own words, upper case. */
export function injuryShort(i: GameLogInjury): string {
  const part = SHORT[i.part] ?? (i.part_text || 'OTHER').toUpperCase();
  return i.tier === null ? part : `${part} T${i.tier}`;
}

/** The severity as a word ("severe"; the notice's own word for one the app does not know). */
export function injuryWord(i: GameLogInjury): string {
  return i.severity === 'other' ? (i.severity_text || 'unknown').toLowerCase() : i.severity;
}

/** Worst first (the Rust order, kept when the list comes as it should). */
export function worstFirst(list: readonly GameLogInjury[] | null | undefined): GameLogInjury[] {
  if (!Array.isArray(list)) return [];
  return [...list].sort((a, b) => (RANK[b.severity] ?? 1) - (RANK[a.severity] ?? 1) || (a.tier ?? 99) - (b.tier ?? 99) || (b.last_ms ?? 0) - (a.last_ms ?? 0));
}

/** "2 min ago": how old the newest notice is. */
export function reportedText(list: readonly GameLogInjury[], now: number): string | null {
  const last = list.reduce<number | null>((m, i) => (i.last_ms !== null && (m === null || i.last_ms > m) ? i.last_ms : m), null);
  if (last === null) return null;
  const min = Math.floor(Math.max(0, now - last) / 60_000);
  return min < 1 ? 'just now' : `${min} min ago`;
}

/** The whole line for a screen reader: "Injuries, last reported 2 min ago: torso severe, tier 1; left arm minor, tier 3". */
export function injuriesSpoken(list: readonly GameLogInjury[], now: number): string {
  const when = reportedText(list, now);
  const parts = list.map((i) => `${SHORT[i.part] ? i.part.replace('_', ' ') : (i.part_text || 'other').toLowerCase()} ${injuryWord(i)}${i.tier === null ? '' : `, tier ${i.tier}`}`);
  return `Injuries${when ? `, last reported ${when}` : ''}: ${parts.join('; ')}`;
}
