/**
 * The body figure (`body` element): which parts Game.log last reported injured, and how badly. Its
 * source is fixed: `game.log.injuries`, the words crates/starorg-telemetry/src/gamelog/injuries.rs
 * `Summary` writes ("TORSO T1 · L ARM T3": worst first, `Part::short` and the tier, " · " between),
 * and `game.log.injuries.count`. Those words are the contract this file reads; tests/designerbody
 * .test.ts pins them to the Rust side's own test.
 *
 * Last reported, never current: the game writes no line when an injury is treated (after
 * 4.10.197), so a part stays marked until the Rust side drops it 30 minutes after its notice. The
 * game pairs a tier with a severity (tier 1 severe, 2 moderate, 3 minor); a part without a tier is
 * a word the app does not know, drawn as a warning. Nothing here is about armour, a suit, a weapon
 * or healing: no signal says any of them. Pure; tests/designerbody.test.ts.
 */
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { isMissing, readSignal, type MissingReading } from './values.ts';

export const BODY_SIGNALS: readonly string[] = ['game.log.injuries', 'game.log.injuries.count'];
/** The longest text the signal carries (crates/starorg-signals table.rs `text(64)`): a longer one is cut. */
export const INJURY_TEXT_MAX = 64;

export const BODY_PARTS = ['head', 'torso', 'left_arm', 'right_arm', 'left_leg', 'right_leg'] as const;
export type BodyPart = (typeof BODY_PARTS)[number];

/** `Part::short` to the part (`OTHER`: a part the notice named in words the app does not know). */
const SHORT: Readonly<Record<string, BodyPart | 'other'>> = {
  HEAD: 'head',
  TORSO: 'torso',
  'L ARM': 'left_arm',
  'R ARM': 'right_arm',
  'L LEG': 'left_leg',
  'R LEG': 'right_leg',
  OTHER: 'other',
};
/** How a part is spoken and written beside the figure. */
export const PART_WORDS: Readonly<Record<BodyPart | 'other', string>> = {
  head: 'head',
  torso: 'torso',
  left_arm: 'left arm',
  right_arm: 'right arm',
  left_leg: 'left leg',
  right_leg: 'right leg',
  other: 'other',
};

/** `danger` severe (tier 1), `warn` moderate (tier 2) or no tier, `minor` tier 3. */
export type InjuryLook = 'danger' | 'warn' | 'minor';
export interface PartInjury {
  tier: 1 | 2 | 3 | null;
  look: InjuryLook;
}
export const lookOfTier = (tier: PartInjury['tier']): InjuryLook => (tier === 1 ? 'danger' : tier === 3 ? 'minor' : 'warn');
const SEVERITY: Readonly<Record<InjuryLook, string>> = { danger: 'severe', warn: 'moderate', minor: 'minor' };

export interface Injuries {
  parts: Partial<Record<BodyPart, PartInjury>>;
  other: PartInjury | null;
}

/**
 * The parts named in the signal's words. A word that is none of `Part::short`'s is skipped, never
 * guessed; at the signal's cap the last word may be cut ("R LEG T" of "R LEG T3"), so it is left
 * out and counted as not named.
 */
export function parseInjuries(text: string): Injuries {
  const out: Injuries = { parts: {}, other: null };
  const words = text.split(' · ');
  if (text.length >= INJURY_TEXT_MAX) words.pop();
  for (const w of words) {
    const m = /^([A-Z]+(?: [A-Z]+)?)(?: T([1-3]))?$/.exec(w.trim());
    const part = m ? SHORT[m[1]!] : undefined;
    if (!m || !part) continue;
    const tier = m[2] ? (Number(m[2]) as 1 | 2 | 3) : null;
    const seen: PartInjury = { tier, look: lookOfTier(tier) };
    // Worst first: a part named twice keeps its first word.
    if (part === 'other') out.other ??= seen;
    else out.parts[part] ??= seen;
  }
  return out;
}

export type BodyState =
  | { t: 'missing'; r: MissingReading }
  /** `unnamed`: counted, but not in the words (cut at the cap). */
  | { t: 'body'; parts: Injuries['parts']; other: PartInjury | null; count: number; unnamed: number };

/** What the figure shows now. A switch that is off wins, so the panel says which one. */
export function bodyOf(values: TelemetrySignals | null): BodyState {
  const text = readSignal(values, 'game.log.injuries');
  const count = readSignal(values, 'game.log.injuries.count');
  if (text.t === 'needs_log' || count.t === 'needs_log') return { t: 'missing', r: { t: 'needs_log' } };
  if (isMissing(count)) return { t: 'missing', r: count };
  const n = count.t === 'number' ? Math.max(0, Math.floor(count.v)) : 0;
  // No injury: the words read N/A (publish.rs `text`), the count 0.
  const { parts, other } = n > 0 && text.t === 'text' ? parseInjuries(text.v) : { parts: {}, other: null };
  const named = Object.keys(parts).length + (other ? 1 : 0);
  return { t: 'body', parts, other, count: n, unnamed: Math.max(0, n - named) };
}

/** A part in a few letters, for the words under a figure too small to carry its tiers. */
const PART_SHORT: Readonly<Record<BodyPart, string>> = { head: 'Head', torso: 'Torso', left_arm: 'L arm', right_arm: 'R arm', left_leg: 'L leg', right_leg: 'R leg' };
/**
 * Each injured part as words ("L arm T1"), in figure order, toned like the part: shown under the
 * figure when it is drawn too small for the tier on each part, so the colour is never alone.
 */
export function partWords(b: BodyState): { text: string; look: InjuryLook }[] {
  if (b.t === 'missing') return [];
  return BODY_PARTS.flatMap((p) => {
    const i = b.parts[p];
    return i ? [{ text: `${PART_SHORT[p]} ${i.tier === null ? 'hurt' : `T${i.tier}`}`, look: i.look }] : [];
  });
}

/** The whole figure in words: "Injuries last reported: torso severe, tier 1; left arm minor, tier 3". */
export function bodySpoken(b: BodyState): string {
  if (b.t === 'missing') return 'Injuries: not known now';
  const said = [...BODY_PARTS.flatMap((p) => (b.parts[p] ? [[p, b.parts[p]!] as const] : [])), ...(b.other ? [['other', b.other] as const] : [])].map(
    ([p, i]) => `${PART_WORDS[p]} ${i.tier === null ? 'injured' : SEVERITY[i.look]}${i.tier === null ? '' : `, tier ${i.tier}`}`,
  );
  if (!said.length && !b.unnamed) return 'No injury reported';
  const more = b.unnamed ? `${said.length ? '; ' : ''}${b.unnamed} more not named` : '';
  return `Injuries last reported: ${said.join('; ')}${more}`;
}

/** The height of one line of words under the figure, at `rowPx`. */
export const BODY_LINE = 1.35;
/** The share of the box the words may take; the figure keeps the rest. */
export const BODY_WORDS_SHARE = 0.45;

/**
 * The lines under the figure that fit a box `h` px high at `rowPx`: whole rows only, never a cut
 * one. When not all fit, the last row that fits says how many more there are (`more(n)`); the
 * spoken text still names every part. None at all when not even one row fits.
 */
export function fitBodyLines<T>(lines: readonly T[], h: number, rowPx: number, more: (n: number) => T): T[] {
  if (!(h > 0) || !(rowPx > 0)) return [];
  const room = Math.max(0, Math.floor((h * BODY_WORDS_SHARE - 4) / (rowPx * BODY_LINE)));
  if (lines.length <= room) return [...lines];
  if (room === 0) return [];
  return [...lines.slice(0, room - 1), more(lines.length - room + 1)];
}
