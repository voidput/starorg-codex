/**
 * Alert sounds, resolution (live telemetry, experimental; docs/plans/specs/alert-sounds.md): from
 * an alert or event and the sound choices to what plays, as plain data. No Tauri, no DOM, no
 * WebAudio: the main window, the display window, node tests and the LAN remote page import it.
 *
 * Two steps:
 * 1. **Choice -> plan** (`planRule`, `planEvent`): the PC's per-alert choices. The backend does
 *    this too (`starorg_core::telemetry::sounds`) and sends the plan with every alert, so a screen
 *    that plays follows the PC without reading its settings; the TS copy serves the settings rows
 *    and the browser mock, and a test keeps both equal on shared cases
 *    (`fixtures/alert-sound-plans.json`).
 * 2. **Plan + this device's preferences -> steps** (`playbackSteps`): volume, mute and "critical
 *    only" belong to the device that plays (the PC's config.toml here, the browser on a paired
 *    device later). Mute never touches toasts or the Alerts panel: only this step.
 */
import type { AlertSeverity, TelemetryAlert, TelemetryAlertRule, TelemetrySoundChoice, TelemetrySoundPlan, TelemetrySoundSettings, TelemetryVoiceLine } from './contract/telemetry';
import { TONE_LABELS } from './alertTones.ts';
import { DEFAULT_VOICE, SYSTEM_VOICE, voiceGroups, voicePack, type VoicePack } from './voicePacks.ts';
import { hasLineIn, hasPackSound, installedVoices, isVoicePack, lineWordsIn, NO_PACKS, packFileId, type InstalledPacks } from './packSounds.ts';

export type { TelemetrySoundChoice as SoundChoice, TelemetrySoundPlan as SoundPlan, TelemetrySoundSettings as SoundSettings };

/** Severity names as the rules file writes them. */
export const SEVERITIES: readonly AlertSeverity[] = ['info', 'warn', 'critical'];

/** A severity's built-in tone (the tone its alerts played before per-alert sounds). */
export function severityToneId(s: string): string {
  return s === 'critical' ? 'critical' : s === 'warn' ? 'warn' : 'info';
}

/** The defaults: each severity its tone, plus speech when the old "Spoken callouts" was on. */
export function migratedSounds(speech: boolean): TelemetrySoundSettings {
  const d = (s: string): TelemetrySoundChoice => (speech ? { kind: 'tone_speech', tone: severityToneId(s) } : { kind: 'tone', tone: severityToneId(s) });
  return { info: d('info'), warn: d('warn'), critical: d('critical'), rules: {}, events: {}, volume: 100, tone_volume: 100, speech_volume: 100, muted: false, critical_only: false, display: false, voice: null, stream: { info: null, warn: null, critical: null, rules: {}, voice: null } };
}

export function severityChoice(s: TelemetrySoundSettings, severity: string): TelemetrySoundChoice {
  return severity === 'critical' ? s.critical : severity === 'warn' ? s.warn : s.info;
}

function planOf(choice: TelemetrySoundChoice, severity: string, words: (alone: boolean) => string | null): TelemetrySoundPlan | null {
  const fallback_tone = severityToneId(severity);
  let p: TelemetrySoundPlan;
  switch (choice.kind) {
    case 'silent':
      return null;
    case 'tone':
      p = { tone: choice.tone, speech: null, file: null, fallback_tone, voice: null };
      break;
    case 'speech':
    case 'voice':
      p = { tone: null, speech: words(true), file: null, fallback_tone, voice: null };
      break;
    case 'tone_speech':
    case 'tone_voice':
      p = { tone: choice.tone, speech: words(false), file: null, fallback_tone, voice: null };
      break;
    case 'file':
      p = { tone: null, speech: null, file: choice.file, fallback_tone, voice: null };
      break;
    case 'pack_sound':
      p = { tone: null, speech: null, file: packFileId(choice.pack, choice.sound), fallback_tone, voice: null };
      break;
  }
  return p.tone || p.speech || p.file ? p : null;
}

const nonEmpty = (s: string | null | undefined): string | null => (s && s.trim() ? s : null);

/**
 * An alert of rule `id`: its own choice, else its severity's (only when the rules file gives the
 * rule a tone, `hasTone`). A choice with speech and no callout says the toast `text` only when it
 * was picked for this rule or is "Spoken" alone (so the migrated defaults speak what they spoke).
 * With speech and a voice pack that has a line for the rule, `voice` names that line (it plays
 * instead of the words; the words stay the fallback). No line: this computer's voice speaks.
 * The pack is the rule's own "Recorded voice" choice, else the callout voice; an own choice
 * naming a pack that is gone or has no line for the rule is passed over (the rule's default).
 */
export function planRule(s: TelemetrySoundSettings, id: string, severity: string, hasTone: boolean, speech: string | null, text: string, packs: InstalledPacks = NO_PACKS): TelemetrySoundPlan | null {
  const own = usableOwn(s.rules[id], id, packs);
  const choice = own ?? (hasTone ? present(severityChoice(s, severity), packs, severity) : null);
  if (!choice) return null;
  const pack = choicePack(choice);
  // A recorded line always has its words: the last resort when the alert has none.
  const lineWords = pack ? nonEmpty(lineWordsIn(packs, pack, id)) : null;
  const p = planOf(choice, severity, (alone) => nonEmpty(speech) ?? (own || alone ? nonEmpty(text) : null) ?? lineWords);
  const v = pack ?? effectiveVoiceIn(s.voice, packs);
  if (p?.speech && hasLineIn(packs, v, id)) p.voice = { pack: v, rule: id };
  return p;
}

/** The callout voice that speaks: this computer's, a bundled pack, or an installed voice pack with sounds on; else the default. */
export function effectiveVoiceIn(v: string | null | undefined, packs: InstalledPacks = NO_PACKS): string {
  if (v === SYSTEM_VOICE || (v && (voicePack(v) || isVoicePack(packs, v)))) return v;
  return DEFAULT_VOICE;
}

/** A severity's or event's choice, or its severity's tone when it names a pack sound that is gone. */
function present(c: TelemetrySoundChoice, packs: InstalledPacks, severity: string): TelemetrySoundChoice {
  return c.kind === 'pack_sound' && !hasPackSound(packs, c.pack, c.sound) ? { kind: 'tone', tone: severityToneId(severity) } : c;
}

/** The voice pack a choice names (a rule's own "Recorded voice"), or null. */
export function choicePack(c: TelemetrySoundChoice): string | null {
  return c.kind === 'voice' || c.kind === 'tone_voice' ? c.pack : null;
}

/** A rule's own choice, unless it names a pack that is gone, switched off or has no line for the rule. */
function usableOwn(c: TelemetrySoundChoice | undefined, id: string, packs: InstalledPacks): TelemetrySoundChoice | null {
  if (!c) return null;
  if (c.kind === 'pack_sound') return hasPackSound(packs, c.pack, c.sound) ? c : null;
  const pack = choicePack(c);
  return pack === null || hasLineIn(packs, pack, id) ? c : null;
}

/** A Game.log event of `kind`: silent unless chosen; speech says `text`. */
export function planEvent(s: TelemetrySoundSettings, kind: string, text: string, packs: InstalledPacks = NO_PACKS): TelemetrySoundPlan | null {
  const c = s.events[kind];
  return c ? planOf(present(c, packs, 'info'), 'info', () => nonEmpty(text)) : null;
}

/** The choice that applies to a rule now, and whether it is the rule's own. */
export function ruleChoice(s: TelemetrySoundSettings, id: string, severity: string, hasTone: boolean): { choice: TelemetrySoundChoice; own: boolean } {
  const own = s.rules[id];
  if (own) return { choice: own, own: true };
  return { choice: hasTone ? severityChoice(s, severity) : { kind: 'silent' }, own: false };
}

/** The settings with one rule's own choice set, or back to its default (`null`). */
export function withRuleChoice(s: TelemetrySoundSettings, id: string, c: TelemetrySoundChoice | null): TelemetrySoundSettings {
  const rules = { ...s.rules };
  if (c === null) delete rules[id];
  else rules[id] = c;
  return { ...s, rules };
}

/** The settings with one event's choice set (silent is no entry). */
export function withEventChoice(s: TelemetrySoundSettings, kind: string, c: TelemetrySoundChoice): TelemetrySoundSettings {
  const events = { ...s.events };
  if (c.kind === 'silent') delete events[kind];
  else events[kind] = c;
  return { ...s, events };
}

/**
 * A choice as a `<select>` value: `silent`, `speech`, `tone:<id>`, `tone_speech:<id>`, `file:<id>`,
 * `voice:<pack>`, `tone_voice:<tone>:<pack>` (config.toml's form).
 */
export function choiceKey(c: TelemetrySoundChoice): string {
  switch (c.kind) {
    case 'silent':
    case 'speech':
      return c.kind;
    case 'tone':
    case 'tone_speech':
      return `${c.kind}:${c.tone}`;
    case 'file':
      return `file:${c.file}`;
    case 'voice':
      return `voice:${c.pack}`;
    case 'tone_voice':
      return `tone_voice:${c.tone}:${c.pack}`;
    case 'pack_sound':
      return `pack:${c.pack}:${c.sound}`;
  }
}

export function parseChoiceKey(k: string): TelemetrySoundChoice | null {
  if (k === 'silent' || k === 'speech') return { kind: k };
  const i = k.indexOf(':');
  if (i < 0) return null;
  const [kind, v] = [k.slice(0, i), k.slice(i + 1)];
  if (!v) return null;
  if (kind === 'tone' || kind === 'tone_speech') return { kind, tone: v };
  if (kind === 'file') return { kind, file: v };
  if (kind === 'voice') return v.includes(':') ? null : { kind, pack: v };
  if (kind === 'tone_voice') {
    const [tone, pack, ...rest] = v.split(':');
    return tone && pack && rest.length === 0 ? { kind, tone, pack } : null;
  }
  if (kind === 'pack') {
    const [pack, sound, ...rest] = v.split(':');
    return pack && sound && rest.length === 0 ? { kind: 'pack_sound', pack, sound } : null;
  }
  return null;
}

/** A pack's name in a sound menu: explicit packs are marked, as in the Callout voice picker. */
export function packLabel(p: Pick<VoicePack, 'name' | 'explicit'>): string {
  return `${p.name}${p.explicit ? ' (explicit language)' : ''}`;
}

/** An alert or event id in words: "missile_locked" -> "Missile locked". */
function words(id: string): string {
  const w = id.replace(/_/g, ' ');
  return w.charAt(0).toUpperCase() + w.slice(1);
}

/**
 * "Siren + spoken", "Spoken", "Silent", "Own: Klaxon", "Santa", "Siren + Santa", "Night flight:
 * Missile locked", "missing: Night flight" (`files`: library id -> name; `packs`: what is
 * installed with sounds on; `packName`: a pack's name when it is not, for "missing: <name>").
 */
export function choiceLabel(c: TelemetrySoundChoice, files: Record<string, string> = {}, packs: InstalledPacks = NO_PACKS, packName: (id: string) => string = (id) => id): string {
  switch (c.kind) {
    case 'pack_sound': {
      const p = packs.packs[c.pack];
      return p && Object.hasOwn(p.sounds, c.sound) ? `${p.name}: ${words(c.sound)}` : `missing: ${packName(c.pack)}`;
    }
    case 'voice':
    case 'tone_voice': {
      const p = voicePack(c.pack);
      const installed = packs.packs[c.pack];
      const name = p ? packLabel(p) : installed?.voice ? installed.name : `missing: ${packName(c.pack)}`;
      return c.kind === 'voice' ? name : `${TONE_LABELS[c.tone] ?? c.tone} + ${name}`;
    }
    case 'silent':
      return 'Silent';
    case 'speech':
      return 'Spoken';
    case 'tone':
      return TONE_LABELS[c.tone] ?? c.tone;
    case 'tone_speech':
      return `${TONE_LABELS[c.tone] ?? c.tone} + spoken`;
    case 'file':
      return `Own: ${files[c.file] ?? 'missing sound'}`;
  }
}

/** One "Recorded voice" group of a rule's Sound menu: the Callout voice picker's category, its packs with a line for the rule. */
export interface RuleVoiceGroup {
  label: string;
  packs: VoicePack[];
}

/**
 * The bundled packs that have a recorded line for rule `id`, grouped and ordered as the Callout
 * voice picker groups them (empty groups left out). Never chosen for the user: only listed.
 */
export function ruleVoiceGroups(id: string, packs: InstalledPacks = NO_PACKS): RuleVoiceGroup[] {
  const bundled = voiceGroups().map((g) => ({ label: g.label, packs: g.packs.filter((p) => hasLineIn(packs, p.id, id)) }));
  // Voice packs installed in Settings -> Add-ons, after the bundled ones.
  const added: VoicePack[] = installedVoices(packs)
    .filter((v) => hasLineIn(packs, v.id, id))
    .map((v) => ({ id: v.id, name: v.name, author: '', voice: null, category: 'funny', explicit: false, lines: {} }));
  return [...bundled, { label: 'Added packs', packs: added }].filter((g) => g.packs.length > 0);
}

/**
 * The tone of a rule's "tone, then recorded voice" entries (one tone, so the menu stays short):
 * the tone the rule plays now (its own choice's, else its default's), else its severity's.
 */
export function voiceComboTone(own: TelemetrySoundChoice | null, dflt: TelemetrySoundChoice, severity: string): string {
  for (const c of [own, dflt]) if (c && (c.kind === 'tone' || c.kind === 'tone_speech' || c.kind === 'tone_voice')) return c.tone;
  return severityToneId(severity);
}

/** A rule's own pack choice that plays the default instead (the pack is gone or has no line for it). */
export function packUnavailable(c: TelemetrySoundChoice | null, id: string, packs: InstalledPacks = NO_PACKS): boolean {
  if (c?.kind === 'pack_sound') return !hasPackSound(packs, c.pack, c.sound);
  const pack = c ? choicePack(c) : null;
  return pack !== null && !hasLineIn(packs, pack, id);
}

/** What the Sounds section says when spoken alerts would be silent; null when none would. */
export interface ToneInstead {
  /** Alerts that speak with no recorded line (they play a tone instead). */
  count: number;
  /** Game.log event sounds that speak (they never have a recorded line). */
  events: number;
  /** The callout voice when it is a pack (its name), else null (this computer's voice). */
  pack: string | null;
}

/**
 * Enabled rules whose alert speaks without a recorded line, and Game.log event sounds that
 * speak: with no speech voice on this computer they play a tone instead (`playbackSteps`'
 * fallback). Counted from the real plans; with "critical alerts only" only critical rules count
 * (nothing else plays; events are info).
 */
export function toneInstead(s: TelemetrySoundSettings, rules: readonly Pick<TelemetryAlertRule, 'id' | 'severity' | 'sound' | 'speech' | 'message' | 'enabled'>[], packs: InstalledPacks = NO_PACKS): ToneInstead | null {
  let count = 0;
  for (const r of rules) {
    if (!r.enabled || (s.critical_only && r.severity !== 'critical')) continue;
    const p = planRule(s, r.id, r.severity, r.sound !== null, r.speech, r.message, packs);
    if (p?.speech && !p.voice) count++;
  }
  const events = s.critical_only ? 0 : Object.keys(s.events).filter((k) => planEvent(s, k, k, packs)?.speech).length;
  if (count === 0 && events === 0) return null;
  const v = effectiveVoiceIn(s.voice, packs);
  return { count, events, pack: voicePack(v)?.name ?? packs.packs[v]?.name ?? null };
}

const plural = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`);

/**
 * The Sounds section's note when this computer has no speech voice and something speaks: which
 * case applies, with the counts (`toneInstead`), or a plain line when none of them counts now.
 */
export function toneInsteadText(t: ToneInstead | null): string {
  if (!t) return "This computer has no speech voice: a spoken callout without a recorded line plays a tone instead.";
  const ev = plural(t.events, 'Game.log event', 'Game.log events');
  const evVerb = t.events === 1 ? 'plays' : 'play';
  if (t.count > 0 && t.pack) {
    const those = t.count === 1 ? 'it plays' : 'those play';
    const more = t.events ? ` ${ev} set to speak ${evVerb} a tone too.` : '';
    return `${t.pack} has no line for ${plural(t.count, 'alert', 'alerts')} and this computer has no speech voice: ${those} a tone instead.${more}`;
  }
  const parts = [t.count ? plural(t.count, 'alert', 'alerts') : null, t.events ? ev : null].filter(Boolean).join(' and ');
  return `This computer has no speech voice, so ${parts} set to speak ${t.count + t.events === 1 ? 'plays' : 'play'} a tone instead.`;
}

/** One device's playback preferences: the PC's from config.toml, a paired device's from its own storage. */
export interface PlaybackPrefs {
  /** 0-100. */
  volume: number;
  tone_volume: number;
  speech_volume: number;
  muted: boolean;
  critical_only: boolean;
}

/** Full volume, not muted: what plays before a device's own preferences are known. */
export const DEFAULT_PREFS: Readonly<PlaybackPrefs> = { volume: 100, tone_volume: 100, speech_volume: 100, muted: false, critical_only: false };

export function prefsOf(s: TelemetrySoundSettings): PlaybackPrefs {
  return { volume: s.volume, tone_volume: s.tone_volume, speech_volume: s.speech_volume, muted: s.muted, critical_only: s.critical_only };
}

/** A tone's peak gain at 100 % (the level tones always had). */
export const TONE_GAIN = 0.18;
/** An own file's gain at 100 % (below full scale; the limiter catches the rest). */
export const FILE_GAIN = 0.7;
/** A voice pack line's gain at 100 % of the spoken callouts' volume (as an own file). */
export const VOICE_GAIN = 0.7;

export type SoundStep =
  | { kind: 'tone'; tone: string; gain: number }
  /** An own file; `fallback` plays instead when it cannot be read or decoded. */
  | { kind: 'file'; file: string; gain: number; fallback: string }
  /**
   * `volume` 0..1 (SpeechSynthesisUtterance, and a voice pack's line); `voice`: that line, played
   * instead of speaking `text`. `fallback` (a tone id, at `fallbackGain`): plays when neither the
   * line nor this computer's voice can speak, so the alert is never silent; set only when the
   * plan has no tone or file of its own.
   */
  | { kind: 'speech'; text: string; volume: number; voice?: TelemetryVoiceLine; fallback?: string; fallbackGain?: number };

/** Why nothing plays, for the settings' note; null when something does. */
export type Silence = 'no-plan' | 'muted' | 'critical-only' | 'volume';

/**
 * What one alert plays on this device: its plan's parts in order (tone or file, then speech), at
 * this device's volumes. Nothing while muted, below critical in "critical only", or at volume 0.
 */
export function playbackSteps(plan: TelemetrySoundPlan | null, severity: AlertSeverity, prefs: PlaybackPrefs): { steps: SoundStep[]; silence: Silence | null } {
  if (!plan) return { steps: [], silence: 'no-plan' };
  if (prefs.muted) return { steps: [], silence: 'muted' };
  if (prefs.critical_only && severity !== 'critical') return { steps: [], silence: 'critical-only' };
  const pct = (v: number) => Math.min(100, Math.max(0, Number.isFinite(v) ? v : 100)) / 100;
  const master = pct(prefs.volume);
  const toneGain = TONE_GAIN * master * pct(prefs.tone_volume);
  const speechVol = master * pct(prefs.speech_volume);
  const steps: SoundStep[] = [];
  if (plan.file && toneGain > 0) steps.push({ kind: 'file', file: plan.file, gain: FILE_GAIN * master * pct(prefs.tone_volume), fallback: plan.fallback_tone });
  else if (plan.tone && toneGain > 0) steps.push({ kind: 'tone', tone: plan.tone, gain: toneGain });
  if (plan.speech && speechVol > 0) {
    // No tone or file of its own: the words' stand-in tone, at the spoken callouts' volume.
    const fallback = plan.tone || plan.file ? {} : { fallback: plan.fallback_tone, fallbackGain: TONE_GAIN * speechVol };
    steps.push({ kind: 'speech', text: plan.speech, volume: speechVol, ...(plan.voice ? { voice: plan.voice } : {}), ...fallback });
  }
  return { steps, silence: steps.length ? null : 'volume' };
}

/** Whether an alert has anything to play (a plan, or a tone or speech of an older backend). */
export function hasSound(a: Pick<TelemetryAlert, 'plan' | 'sound' | 'speech'>): boolean {
  return !!(a.plan || a.sound || a.speech);
}

/** The plan of an alert, from an older backend's tone and speech when it carries none. */
export function planOfAlert(a: Pick<TelemetryAlert, 'plan' | 'sound' | 'speech' | 'severity'>): TelemetrySoundPlan | null {
  if (a.plan) return a.plan;
  if (!a.sound && !a.speech) return null;
  return { tone: a.sound, speech: a.speech, file: null, fallback_tone: severityToneId(a.severity), voice: null };
}

/**
 * Who plays on the PC, so a sound never plays twice with both windows open: the display window
 * while it is open, "Play sounds in the display window" is on and its audio runs, else the main
 * window. `displayAudio`: whether the display's audio runs as the display last said (display.ts
 * `readDisplayAudio`), null when it never said (then the display, as before).
 *
 * The handover: a display opened with the game is never focused, so its audio can wait for a
 * tap (or the OS suspends it); while it does, the main window plays instead of nobody.
 */
export function soundOwner(displayPlays: boolean, displayOpen: boolean, displayAudio: boolean | null = null): 'main' | 'display' {
  return displayPlays && displayOpen && displayAudio !== false ? 'display' : 'main';
}

/**
 * Whether this window plays an alert (one owner, `soundOwner`). `inDisplay`: this is the display
 * window; `displayOpen`: the main window's view of whether the display is open (the display is,
 * by being this window). `displayPlays`: "Play sounds in the display window", null before the
 * settings are read (then the main window plays, as before per-alert sounds). `displayAudio`:
 * whether the display's audio runs (the display's own state in the display, what it last wrote
 * in the main window), so both windows decide on the same value. With several displays open only
 * the lowest one is "the display" (display.ts `lowestSlot`): `lowest` false, another display, never
 * plays, and the main window goes by the lowest one's audio.
 */
export function playsHere(displayPlays: boolean | null, inDisplay: boolean, displayOpen: boolean, displayAudio: boolean | null = null, lowest = true): boolean {
  if (displayPlays === null) return !inDisplay;
  if (inDisplay && !lowest) return false;
  return soundOwner(displayPlays, inDisplay || displayOpen, displayAudio) === (inDisplay ? 'display' : 'main');
}

/** "2.4 s", "980 ms". */
export function durationText(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms)} ms`;
}
