/**
 * Alert sounds in the stream overlay ("Play alert sounds in the overlay", off by default;
 * docs/telemetry-overlay.md). The page plays what an alert card carries (`AlertData.sound`, the
 * PC's plan without its words: overlay/project.rs `overlay_sound`) through the app's own
 * playback: soundPlan.ts resolves the steps, telemetryAlerts.ts' `AlertPlayer` plays one alert
 * at a time with critical alerts cutting in, alertSound.ts makes the sound. Full volume here:
 * the PC's volume, mute and "critical only" belong to the app window, and OBS's mixer sets this
 * source's level.
 *
 * Never this computer's speech (`allowSpeech(false)`): a spoken step plays its voice pack line,
 * else its stand-in tone, the rule the app has for a computer with no voice.
 */
import type { TelemetryAlert, TelemetrySoundPlan } from '../contract/telemetry';
import { DEFAULT_PREFS, playbackSteps, type SoundStep } from '../soundPlan.ts';
import { AlertPlayer, type PlayerHost } from '../telemetryAlerts.ts';
import type { AlertData } from './types';

/** Ids the page plays: the app's own tone, pack and rule ids are short lower-case words. */
const ID = /^[a-z0-9_]{1,48}$/;

/** The alert as the shared player takes it, or null when the card carries no sound. */
export function soundAlert(a: AlertData, now: number): TelemetryAlert | null {
  const s = a.sound;
  if (!s || !ID.test(s.fallback_tone)) return null;
  const tone = s.tone && ID.test(s.tone) ? s.tone : null;
  const voice = s.voice && ID.test(s.voice.pack) && ID.test(s.voice.rule) ? { pack: s.voice.pack, rule: s.voice.rule } : null;
  // The words are never served; the card's own title stands in (never spoken here: it only
  // marks that the plan speaks, so its line or its stand-in tone plays).
  const speech = s.spoken ? a.title || 'Alert' : null;
  if (!tone && !speech) return null;
  const plan: TelemetrySoundPlan = { tone, speech, file: null, fallback_tone: s.fallback_tone, voice };
  return { rule: a.rule, severity: a.severity, text: a.title, speech, sound: tone, value: null, at_ms: now, test: false, plan, pc_sound: true, sound_only: false };
}

/** What one alert plays here: its plan at full volume (OBS sets the level). */
export function overlaySteps(a: TelemetryAlert): SoundStep[] {
  return playbackSteps(a.plan, a.severity, DEFAULT_PREFS).steps;
}

/** The page's player over the app's playback (`play` and `stopAll` from alertSound.ts). */
export function overlayPlayer(audio: Pick<PlayerHost, 'play' | 'stopAll'>): AlertPlayer {
  return new AlertPlayer({ steps: overlaySteps, play: audio.play, stopAll: audio.stopAll });
}
