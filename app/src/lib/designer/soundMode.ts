/**
 * The `sounds` element: how the alerts sound on this PC, in three choices. The window that has the
 * alert settings offers them here (lib/stores/telemetryAlerts.svelte.ts); a paired device and a
 * stream have none, so there the element only says that the PC decides. Pure, node tests
 * (tests/designersounds.test.ts).
 */
import type { TelemetryAlertSettings } from '../contract/telemetry.ts';

export const SOUND_MODES = ['on', 'critical', 'off'] as const;
export type SoundMode = (typeof SOUND_MODES)[number];
export const SOUND_MODE_LABEL: Readonly<Record<SoundMode, string>> = { on: 'On', critical: 'Critical only', off: 'Off' };
export const SOUND_MODE_SAYS: Readonly<Record<SoundMode, string>> = { on: 'every alert has its sound', critical: 'only critical alerts have a sound', off: 'no alert has a sound' };
export const NO_SOUND_HOST = 'Set on the PC';

/** What is heard now. No sound is chosen (Off, In app) or it is muted: off. */
export function soundModeOf(s: Pick<TelemetryAlertSettings, 'notifications' | 'sounds'>): SoundMode {
  if (s.notifications !== 'in_app_sound' || s.sounds.muted) return 'off';
  return s.sounds.critical_only ? 'critical' : 'on';
}

export interface SoundHost {
  /** Null until the settings are read. */
  readonly mode: SoundMode | null;
  readonly busy: boolean;
  set(m: SoundMode): void;
  load(): void;
}
let host: SoundHost | null = null;
export const offerSounds = (h: SoundHost): void => void (host = h);
export const soundHost = (): SoundHost | null => host;
