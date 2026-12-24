/**
 * Installed content packs as the alert sounds see them (docs/plans/specs/v2-content-packs.md;
 * mirrors `starorg_core::telemetry::sounds::InstalledPacks` and the app's `Store::sound_index`):
 * the packs with their sounds switched on, which may be named by a `pack_sound` choice, and the
 * voice packs among them, which may be the callout voice or a rule's recorded voice. A choice
 * whose pack is gone or switched off plays the default (soundPlan.ts). Pure: node tests import it.
 */
/** The part of the Packs list (`PacksStatus`) read here; no contract import, so the overlay page can load this file. */
interface PacksList {
  packs: readonly { info: { id: string; name: string; sounds_kind: string }; kinds_on: readonly string[]; sounds: readonly { alert: string }[] }[];
}
import { voicePack } from './voicePacks.ts';

export interface InstalledPack {
  name: string;
  voice: boolean;
  /** Sound id (an alert id) -> the words of its line ('' when none). */
  sounds: Record<string, string>;
}

export interface InstalledPacks {
  packs: Record<string, InstalledPack>;
}

export const NO_PACKS: InstalledPacks = { packs: {} };

/** The packs with sounds on, from the Packs list (installed packs only; dev folders are not offered). */
export function soundIndex(s: PacksList | null | undefined): InstalledPacks {
  const packs: Record<string, InstalledPack> = {};
  for (const p of s?.packs ?? []) {
    if (!p.kinds_on.includes('sounds') || !p.sounds.length) continue;
    packs[p.info.id] = { name: p.info.name, voice: p.info.sounds_kind === 'voice', sounds: Object.fromEntries(p.sounds.map((x) => [x.alert, ''])) };
  }
  return { packs };
}

export function hasPackSound(i: InstalledPacks, pack: string, sound: string): boolean {
  return Object.hasOwn(i.packs[pack]?.sounds ?? {}, sound);
}

export function isVoicePack(i: InstalledPacks, pack: string): boolean {
  return !!i.packs[pack]?.voice;
}

/** A bundled pack's line, else an installed voice pack's (bundled wins on the same id). */
export function hasLineIn(i: InstalledPacks, pack: string, rule: string): boolean {
  const b = voicePack(pack);
  if (b) return Object.hasOwn(b.lines, rule);
  return isVoicePack(i, pack) && hasPackSound(i, pack, rule);
}

export function lineWordsIn(i: InstalledPacks, pack: string, rule: string): string | null {
  const b = voicePack(pack);
  if (b) return b.lines[rule] ?? null;
  // An installed pack's own text is never spoken or sent on: the alert's id in words (as Rust).
  return isVoicePack(i, pack) && hasPackSound(i, pack, rule) ? rule.replace(/_/g, ' ') : null;
}

/** A plan's `file` for a pack sound (the PC's windows load it with `packs_sound_data`). */
export function packFileId(pack: string, sound: string): string {
  return `pack:${pack}:${sound}`;
}

/** `pack:<pack>:<sound>` back to its parts; null for an own library id or anything else. */
export function parsePackFileId(id: string): { pack: string; sound: string } | null {
  const m = /^pack:([a-z0-9._-]{1,64}):([a-z0-9_]{1,48})$/.exec(id);
  return m ? { pack: m[1]!, sound: m[2]! } : null;
}

/** The installed voice packs, by name, for the Callout voice picker. */
export function installedVoices(i: InstalledPacks): { id: string; name: string; lines: number }[] {
  return Object.entries(i.packs)
    .filter(([id, p]) => p.voice && !voicePack(id))
    .map(([id, p]) => ({ id, name: p.name, lines: Object.keys(p.sounds).length }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** The installed packs with sounds, by name, for a Sound menu ("Pack: Night flight"). */
export function packSoundGroups(i: InstalledPacks): { id: string; name: string; sounds: string[] }[] {
  return Object.entries(i.packs)
    .map(([id, p]) => ({ id, name: p.name, sounds: Object.keys(p.sounds).sort() }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/**
 * What a Callout voice select shows: the saved pack itself when it is an added pack that is gone
 * or switched off (its option reads "missing: <name>"), else the voice that speaks.
 */
export function voiceSelectValue(saved: string | null | undefined, i: InstalledPacks, effective: string): string {
  return saved && saved !== effective && !voicePack(saved) && /^[a-z0-9._-]{1,64}$/.test(saved) ? saved : effective;
}

/** A pack's name for "missing: <name>": the Packs list's (installed but off), else its id (removed). */
export function packNameOf(s: PacksList | null | undefined, id: string): string {
  return s?.packs.find((p) => p.info.id === id)?.info.name ?? id;
}
