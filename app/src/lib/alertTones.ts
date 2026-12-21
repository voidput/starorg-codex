/**
 * The built-in alert tones (live telemetry, experimental; docs/plans/specs/alert-sounds.md): short
 * patterns generated with WebAudio oscillators. No audio file is shipped and nothing comes from the
 * game. The ids are `starorg_core::telemetry::sounds::TONE_IDS` (a test keeps them equal); the
 * first three are the tones alerts played before per-alert sounds, unchanged.
 *
 * Pure data and arithmetic: no DOM, so node tests and the LAN remote page can import it.
 */

/** One tone: `beeps` notes of `beepMs`, `gapMs` apart. */
export interface TonePattern {
  /** Hz of every note, unless `steps` names one per note. */
  freq: number;
  beeps: number;
  beepMs: number;
  gapMs: number;
  wave: 'sine' | 'square' | 'triangle' | 'sawtooth';
  /** Hz per note, cycled (a two-note chime, a siren). */
  steps?: number[];
  /** Each note glides from its frequency to this one (a rise or a fall). */
  sweepTo?: number;
}

export const TONES: Record<string, TonePattern> = {
  info: { freq: 880, beeps: 1, beepMs: 140, gapMs: 0, wave: 'sine' },
  warn: { freq: 660, beeps: 2, beepMs: 130, gapMs: 90, wave: 'triangle' },
  critical: { freq: 990, beeps: 3, beepMs: 110, gapMs: 60, wave: 'square' },
  chime: { freq: 1047, beeps: 2, beepMs: 170, gapMs: 30, wave: 'sine', steps: [1047, 1319] },
  ping: { freq: 1568, beeps: 1, beepMs: 80, gapMs: 0, wave: 'sine' },
  rise: { freq: 440, beeps: 1, beepMs: 360, gapMs: 0, wave: 'triangle', sweepTo: 1320 },
  fall: { freq: 1320, beeps: 1, beepMs: 360, gapMs: 0, wave: 'triangle', sweepTo: 440 },
  pulse: { freq: 520, beeps: 4, beepMs: 70, gapMs: 50, wave: 'sine' },
  knock: { freq: 196, beeps: 2, beepMs: 70, gapMs: 120, wave: 'square' },
  siren: { freq: 700, beeps: 4, beepMs: 150, gapMs: 0, wave: 'sawtooth', steps: [700, 1000] },
};

/** Menu names, in menu order. */
export const TONE_LABELS: Record<string, string> = {
  info: 'Info beep',
  warn: 'Warning double beep',
  critical: 'Critical triple beep',
  chime: 'Chime',
  ping: 'Ping',
  rise: 'Rising',
  fall: 'Falling',
  pulse: 'Pulse',
  knock: 'Low knock',
  siren: 'Siren',
};

export const TONE_IDS = Object.keys(TONES);

/** The note frequencies of a pattern, one per beep. */
export function noteFreqs(p: TonePattern): number[] {
  return Array.from({ length: p.beeps }, (_, i) => (p.steps?.length ? p.steps[i % p.steps.length]! : p.freq));
}

/** How long a pattern plays, ms. */
export function toneMs(p: TonePattern): number {
  return p.beeps * p.beepMs + Math.max(0, p.beeps - 1) * p.gapMs + 20;
}

/** A tone by id; an unknown id plays the severity's tone (the rules file's old ids keep working). */
export function tonePattern(id: string | null, severity: 'info' | 'warn' | 'critical' = 'info'): TonePattern | null {
  if (!id) return null;
  return TONES[id] ?? TONES[severity]!;
}
