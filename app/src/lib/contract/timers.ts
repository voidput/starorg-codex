/**
 * Hangar and contested-zone timers (Rust: contract/timers.rs; docs/plans/specs/v21-timers-sounds-links.md
 * 1 and 2). What the player set is kept in `timers.json` in the app's config folder; every moment is
 * worked out from this PC's clock. No network request, and Live telemetry is not needed. The page
 * counts down to the moments in a view and asks again at `refresh_at_ms`.
 */
import { call } from './client';

/** Where the hangar timing comes from: the values built into this version, or the player's correction. */
export type TimingSource = 'built_in' | 'offset' | 'just_opened' | 'just_closed';
/** One of the five hangar lights. */
export type TimerLight = 'green' | 'red' | 'off';

export interface HangarTiming {
  source: TimingSource;
  /** The game patch the built-in values were read on, and when (Unix ms). */
  patch: string;
  values_ms: number;
  /** Seconds the hangars are further along than the built-in values say. */
  offset_s: number;
  /** When the player corrected it; null for the built-in values. */
  set_at_ms: number | null;
  open_ms: number;
  closed_ms: number;
}

export interface HangarView {
  open: boolean;
  /** When the doors open or close next (Unix ms). */
  changes_at_ms: number;
  /** Lights 1 to 5, and when each shows something else. */
  lights: TimerLight[];
  light_changes_at_ms: number[];
  timing: HangarTiming;
}

export interface CountdownView {
  id: string;
  name: string;
  minutes: number;
  /** Its end is something falling in (the mine hole), not something ready. */
  implodes: boolean;
  /** The player's own: it can be removed. */
  own: boolean;
  /** Null: not started. In the past: done. */
  ends_at_ms: number | null;
}

export interface VaultView {
  /** When the player saw it open; the rest is null until then. */
  opened_ms: number | null;
  open: boolean | null;
  changes_at_ms: number | null;
}

/** Each timer's alerts, off until the player turns them on, and how early the hangar's warnings come. */
export interface TimerAlertSwitches {
  hangar: boolean;
  zone: boolean;
  vault: boolean;
  opening_lead_min: number;
  closing_lead_min: number;
}

/** One alert the timers can give (`crates/starorg-core/data/timer-alerts.json`). */
export interface TimerAlertKind {
  /** The key of its sound choice, as an alert rule's id. */
  id: string;
  /** The switch it is behind. */
  timer: 'hangar' | 'zone' | 'vault';
  severity: 'info' | 'warn' | 'critical';
  label: string;
  /** What this computer's voice says, unless a voice pack has a recorded line. */
  speech: string;
}

export interface TimersView {
  now_ms: number;
  /** The first moment one of these answers is no longer true. */
  refresh_at_ms: number;
  hangar: HangarView;
  countdowns: CountdownView[];
  vault: VaultView;
  alerts: TimerAlertSwitches;
  alert_kinds: TimerAlertKind[];
  max_own: number;
  /** False: a newer version of the app made the file; it is not read and never written over. */
  readable: boolean;
  /** The file could not be read (damaged, or a value out of range): these are the defaults, and the next change keeps the file aside. */
  damaged: boolean;
}

/** One change the player makes (Rust `starorg_core::timers::Change`). */
export type TimersChange =
  | { do: 'just_opened' }
  | { do: 'just_closed' }
  | { do: 'offset'; seconds: number }
  | { do: 'built_in' }
  | { do: 'start'; id: string }
  | { do: 'stop'; id: string }
  | { do: 'add'; name: string; minutes: number }
  | { do: 'remove'; id: string }
  | { do: 'vault_opened' }
  | { do: 'vault_clear' }
  | { do: 'alerts'; alerts: TimerAlertSwitches };

export interface TimersCommandMap {
  timers_get: [Record<string, never>, TimersView];
  timers_change: [{ req: TimersChange }, TimersView];
}

/** Same order as `TIMERS_COMMAND_NAMES` in contract/timers.rs. */
export const TIMERS_COMMANDS = ['timers_get', 'timers_change'] as const satisfies readonly (keyof TimersCommandMap)[];

/** A timer changed in some window: read them again (no payload). */
export const TIMERS_EVENT = 'timers';
/** The timers' alerts that just came due (`TelemetryAlert[]`). */
export const TIMER_ALERTS_EVENT = 'timer-alerts';

export const timersApi = {
  get: () => call('timers_get', {}),
  change: (req: TimersChange) => call('timers_change', { req }),
};
