/**
 * Voice packs: recorded callouts bundled with the app (docs/plans/specs/alert-sounds.md "Voice
 * packs"). Pure data and helpers (no DOM): the settings picker, the sound resolution mirror
 * (soundPlan.ts) and node tests read it. The index is generated from the pack folders by
 * `scripts/voice_packs.py index`; the Rust side embeds the same file
 * (`starorg_core::telemetry::voice`) and is the one that decides what an alert plays.
 */
import index from '../assets/voice/index.json' with { type: 'json' };

/** This computer's own speech voice: no pack. */
export const SYSTEM_VOICE = 'system';

/** The voice of everyone who never picked one: this computer's, every pack is opt-in (mirrors `starorg_core::telemetry::voice::DEFAULT_VOICE`; a test keeps them equal). */
export const DEFAULT_VOICE: string = SYSTEM_VOICE;

export type VoiceCategory = 'male' | 'female' | 'funny' | 'rude';

export interface VoicePack {
  id: string;
  name: string;
  author: string;
  /** The voice's own name, for the credits. */
  voice: string | null;
  category: VoiceCategory;
  /** Strong language: marked in the picker, never the default. */
  explicit: boolean;
  /** Rule id -> the words of its recorded line. */
  lines: Record<string, string>;
}

export const VOICE_PACKS: readonly VoicePack[] = (index as { packs: VoicePack[] }).packs;

/** The picker's groups, in order. */
export const CATEGORY_LABEL: Record<VoiceCategory, string> = {
  male: 'Normal male',
  female: 'Normal female',
  funny: 'Funny',
  rude: 'Rude',
};

export function voicePack(id: string): VoicePack | null {
  return VOICE_PACKS.find((p) => p.id === id) ?? null;
}

/** The voice that speaks: the user's pick when it still exists, else the default. */
export function effectiveVoice(v: string | null | undefined): string {
  if (v === SYSTEM_VOICE || (v && voicePack(v))) return v;
  return DEFAULT_VOICE;
}

export function hasLine(voice: string, rule: string): boolean {
  return Object.hasOwn(voicePack(voice)?.lines ?? {}, rule);
}

/** Packs grouped by category, in the picker's order; empty groups left out. */
export function voiceGroups(): { category: VoiceCategory; label: string; packs: VoicePack[] }[] {
  return (Object.keys(CATEGORY_LABEL) as VoiceCategory[])
    .map((category) => ({ category, label: CATEGORY_LABEL[category], packs: VOICE_PACKS.filter((p) => p.category === category) }))
    .filter((g) => g.packs.length > 0);
}

/** Lines a Test plays, best first: the missile stages, then any line the pack has. */
const SAMPLE_ORDER = ['missile_incoming', 'missile_locked', 'missile_lock'];

/** A line pack `voice` really has, for its Test button, or null (this computer's voice). */
export function sampleLine(voice: string): { rule: string; text: string } | null {
  const p = voicePack(voice);
  if (!p) return null;
  const rule = SAMPLE_ORDER.find((r) => Object.hasOwn(p.lines, r)) ?? Object.keys(p.lines)[0];
  return rule ? { rule, text: p.lines[rule] || 'Voice test' } : null;
}

/** "Sedona, James - English Butler, ...": the voices the bundled lines were generated with. */
export function voiceCredits(): string {
  return VOICE_PACKS.map((p) => p.voice || p.name).join(', ');
}
