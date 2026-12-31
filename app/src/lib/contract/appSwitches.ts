/**
 * App switches (Rust: contract/app_switches.rs; docs/plans/specs/cockpit-controls.md, 1): the few
 * parts of the app a cockpit turns on and off. A closed list with one read and one write over it;
 * the answer holds a name, a state and a short reason, and nothing else of the part behind it.
 */
import { call } from './client';

/** Every switch, in the order the editor lists them. */
export type AppSwitchId = 'telemetry' | 'alert_sounds' | 'game_overlay' | 'stream_overlay' | 'relay' | 'plugin_bridge' | 'plugin_joysticks' | 'plugin_nav' | 'plugin_trades' | 'plugin_settings_backup' | 'plugin_dumpers';

/** Why something that is on does nothing now. */
export type AppSwitchPhase = 'waiting' | 'not_connected' | 'failed';

export interface AppSwitchState {
  id: AppSwitchId;
  /** The app's own name for it, never a design's. */
  name: string;
  /** null: the app cannot say now. */
  on: boolean | null;
  /** On, and not working now; null: it works, or it is off. */
  phase: AppSwitchPhase | null;
  /** It can be pressed now. Off is always possible for one that is on. */
  available: boolean;
  /** Why it cannot, in a few words. */
  reason: string | null;
  /** Switching it on asks on the PC first. */
  asks: boolean;
}

/** A switch this version does not have is left out. */
export interface AppSwitches {
  switches: AppSwitchState[];
}

export interface AppSwitchSetRequest {
  id: AppSwitchId;
  on: boolean;
}

/** `asked`: nothing changed, the main window asks (always for what sends or serves data). */
export type AppSwitchOutcome = 'done' | 'asked';

/** What happened, and every switch as the app reports it now. */
export interface AppSwitchSetResult {
  outcome: AppSwitchOutcome;
  switches: AppSwitchState[];
}

/** The main window: open the question of this switch. */
export interface AppSwitchAsk {
  id: AppSwitchId;
  on: boolean;
}

export interface AppSwitchCommandMap {
  app_switches_get: [Record<string, never>, AppSwitches];
  app_switch_set: [{ req: AppSwitchSetRequest }, AppSwitchSetResult];
}

/** Same order as `APP_SWITCH_COMMAND_NAMES` in contract/app_switches.rs. */
export const APP_SWITCH_COMMANDS = ['app_switches_get', 'app_switch_set'] as const satisfies readonly (keyof AppSwitchCommandMap)[];

/** To the main window only ({@link AppSwitchAsk}). */
export const APP_SWITCH_ASK_EVENT = 'app-switch-ask';

export const appSwitchesApi = {
  get: () => call('app_switches_get', {}),
  set: (req: AppSwitchSetRequest) => call('app_switch_set', { req }),
};
