/**
 * Which sounds an edit changes: this PC's, the stream overlay's, or both
 * (docs/plans/specs/alert-sounds.md "Stream sounds"). The stream follows the PC until a choice is
 * set apart for it (`TelemetrySoundSettings.stream`, Rust `SoundSettings::for_stream`). The rows
 * edit plain settings; `applyScope` turns the edit into what is saved. Pure: no Tauri, no DOM.
 */
import type { AlertSeverity, TelemetrySoundSettings, TelemetryStreamSounds } from './contract/telemetry';
import { DEFAULT_VOICE } from './voicePacks.ts';

export type SoundScope = 'both' | 'pc' | 'stream';

export const SOUND_SCOPES: { id: SoundScope; label: string }[] = [
  { id: 'both', label: 'Both' },
  { id: 'pc', label: 'My sounds' },
  { id: 'stream', label: 'Stream' },
];

export const SCOPE_SAYS: Record<SoundScope, string> = {
  both: 'A change counts on this PC and on your stream. Sounds you set apart for the stream stay as they are.',
  pc: 'A change counts on this PC only. Your stream keeps what it plays now.',
  stream: 'A change counts on your stream overlays only. What you hear on this PC stays.',
};

const SEVERITIES: readonly AlertSeverity[] = ['info', 'warn', 'critical'];

export const noStreamSounds = (): TelemetryStreamSounds => ({ info: null, warn: null, critical: null, rules: {}, voice: null });

/** The settings as the stream plays them (Rust `SoundSettings::for_stream`). */
export function forStream(s: TelemetrySoundSettings): TelemetrySoundSettings {
  const own = s.stream;
  const rules = { ...s.rules };
  for (const [id, c] of Object.entries(own.rules)) {
    if (c) rules[id] = c;
    else delete rules[id];
  }
  return { ...s, info: own.info ?? s.info, warn: own.warn ?? s.warn, critical: own.critical ?? s.critical, rules, voice: own.voice ?? s.voice, stream: noStreamSounds() };
}

const same = (a: unknown, b: unknown) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/**
 * What to save after an edit. `edited` is the saved settings with the edit in it; under `stream`,
 * `forStream(saved)` with the edit in it. `pc` first pins what the stream plays of whatever the
 * edit changed; `stream` keeps the PC's settings and stores only the change. What ends up the same
 * on both is linked again.
 */
export function applyScope(saved: TelemetrySoundSettings, edited: TelemetrySoundSettings, scope: SoundScope): TelemetrySoundSettings {
  if (scope === 'both') return tidy({ ...edited, stream: saved.stream });
  const before = scope === 'stream' ? forStream(saved) : saved;
  const from = scope === 'stream' ? edited : before;
  const stream: TelemetryStreamSounds = { ...saved.stream, rules: { ...saved.stream.rules } };
  // Under `pc` a choice already set apart stays; under `stream` the edit replaces it.
  const free = (isSet: boolean) => scope === 'stream' || !isSet;
  for (const sev of SEVERITIES) if (!same(before[sev], edited[sev]) && free(stream[sev] !== null)) stream[sev] = from[sev];
  if (before.voice !== edited.voice && free(stream.voice !== null)) stream.voice = from.voice ?? DEFAULT_VOICE;
  for (const id of new Set([...Object.keys(before.rules), ...Object.keys(edited.rules)])) {
    if (!same(before.rules[id], edited.rules[id]) && free(Object.hasOwn(stream.rules, id))) stream.rules[id] = from.rules[id] ?? null;
  }
  return tidy({ ...(scope === 'stream' ? saved : edited), stream });
}

/** A stream choice equal to the PC's is no difference: it follows the PC again. */
function tidy(s: TelemetrySoundSettings): TelemetrySoundSettings {
  const stream: TelemetryStreamSounds = { ...s.stream, rules: Object.fromEntries(Object.entries(s.stream.rules).filter(([id, c]) => !same(c, s.rules[id]))) };
  for (const sev of SEVERITIES) if (same(stream[sev], s[sev])) stream[sev] = null;
  if (stream.voice === (s.voice ?? DEFAULT_VOICE)) stream.voice = null;
  return { ...s, stream };
}

/** How many choices the stream has of its own. */
export function streamCount(s: TelemetrySoundSettings): number {
  return SEVERITIES.filter((sev) => s.stream[sev] !== null).length + Object.keys(s.stream.rules).length + (s.stream.voice === null ? 0 : 1);
}

/** Whether the stream has its own choice for `what`: a severity, `voice`, or `rule:<id>`. */
export function isApart(s: TelemetrySoundSettings, what: string): boolean {
  if (what.startsWith('rule:')) return Object.hasOwn(s.stream.rules, what.slice(5));
  return s.stream[what as AlertSeverity | 'voice'] !== null;
}

/** The stream follows the PC again for `what` (as in `isApart`), or for everything (`null`). */
export function linked(s: TelemetrySoundSettings, what: string | null): TelemetrySoundSettings {
  if (what === null) return { ...s, stream: noStreamSounds() };
  if (!what.startsWith('rule:')) return { ...s, stream: { ...s.stream, [what]: null } };
  const rules = { ...s.stream.rules };
  delete rules[what.slice(5)];
  return { ...s, stream: { ...s.stream, rules } };
}
