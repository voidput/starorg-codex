/**
 * The `app_switch` element: one part of the app on or off from a cockpit
 * (docs/plans/specs/cockpit-controls.md, 1). The app's windows offer the switches here
 * (lib/stores/appSwitches.svelte.ts); a paired device, a stream, the overlay over the game and the
 * designer's drawings have none, so there the element only says that it is set on the PC. What is
 * shown is what the app reports, never what was tapped. Pure, node tests (tests/appswitches.test.ts).
 */
import type { AppSwitchId, AppSwitchState } from '../contract/appSwitches.ts';
import { SWITCH_IDS, type SwitchId } from './switchIds.ts';
import type { IconName } from './panel.ts';
import type { KeyFaceView, PageNav } from './keys.ts';

export { SWITCH_IDS, type SwitchId };

/** Names for the editor and for where the app does not answer; a live switch has the app's own (`AppSwitchState.name`). */
export const SWITCH_LABEL: Readonly<Record<SwitchId, string>> = {
  telemetry: 'Live telemetry',
  alert_sounds: 'Alert sounds',
  game_overlay: 'Game overlay',
  stream_overlay: 'Stream overlay',
  relay: 'Relay sharing',
  page_follow: 'Page follow',
  plugin_bridge: 'Telemetry bridge',
  plugin_joysticks: 'Joystick slots',
  plugin_nav: 'Navigation',
  plugin_trades: 'Trade log',
  plugin_settings_backup: 'Settings backup',
  plugin_dumpers: "Dumper's Repo",
};

/** The icon of a switch that names none. */
export const SWITCH_ICON: Readonly<Record<SwitchId, IconName>> = {
  telemetry: 'activity',
  alert_sounds: 'volume-2',
  game_overlay: 'layers',
  stream_overlay: 'radio',
  relay: 'users',
  page_follow: 'waypoints',
  plugin_bridge: 'plug',
  plugin_joysticks: 'sliders-horizontal',
  plugin_nav: 'navigation',
  plugin_trades: 'package',
  plugin_settings_backup: 'shield-check',
  plugin_dumpers: 'satellite-dish',
};

/** The plugin behind a switch (Rust: `AppSwitch::plugin`). */
export const SWITCH_PLUGIN: Readonly<Partial<Record<AppSwitchId, string>>> = {
  plugin_bridge: 'tools.starorg.bridge',
  plugin_joysticks: 'tools.starorg.joysticks',
  plugin_nav: 'tools.starorg.nav',
  plugin_trades: 'tools.starorg.tradelog',
  plugin_settings_backup: 'tools.starorg.settingsbackup',
  plugin_dumpers: 'tools.starorg.dumpers',
};

export const NO_SWITCH_HOST = 'Set on the PC';
export const NOT_IN_VERSION = 'Not in this version';

export interface SwitchHost {
  /** Null until the app has answered. */
  readonly states: readonly AppSwitchState[] | null;
  /** The switches whose press is on its way. */
  busy(id: AppSwitchId): boolean;
  /** Why the last press did nothing, for a moment; and "Asked on the PC". */
  note(id: AppSwitchId): string | null;
  set(id: AppSwitchId, on: boolean): void;
  /** Keep the states read while a switch shows. Returns the stop. */
  hold(): () => void;
}
let host: SwitchHost | null = null;
export const offerSwitches = (h: SwitchHost): void => void (host = h);
export const switchHost = (): SwitchHost | null => host;

export interface SwitchView {
  face: KeyFaceView;
  /** Why it cannot be pressed; null: it can. */
  reason: string | null;
  /** What a press asks for; null with nothing to press. */
  to: boolean | null;
}

const words = (on: boolean | null, asks: boolean): string => (on === null ? '' : on ? 'On' : asks ? 'Off, asks first' : 'Off');

/** One of the app's switches as it is drawn. `states` null: not answered yet; `hosted` false: not on the PC. */
export function switchView(id: SwitchId, states: readonly AppSwitchState[] | null, hosted: boolean, busy = false, icon?: IconName): SwitchView {
  const s = states?.find((x) => x.id === id) ?? null;
  const base = { tone: null, label: s?.name ?? SWITCH_LABEL[id], icon: icon ?? SWITCH_ICON[id] };
  const still = (reason: string | null, look: KeyFaceView['look'] = 'plain', word = ''): SwitchView => ({ face: { ...base, look, word }, reason, to: null });
  // In sight, not only in a tooltip: a phone has none.
  if (!hosted) return still(NO_SWITCH_HOST, 'plain', NO_SWITCH_HOST);
  if (!states) return still(null, 'unknown');
  if (!s) return still(NOT_IN_VERSION);
  if (busy) return still(null, 'moving', words(s.on, false));
  const look = s.on === null ? 'unknown' : s.on ? 'on' : 'off';
  if (!s.available || s.on === null) return still(s.reason ?? 'Not known now', look, words(s.on, false));
  return { face: { ...base, look, word: words(s.on, s.asks) }, reason: null, to: !s.on };
}

/** "Page follow": whether the pages of this screen follow what the player does. It works wherever pages do. */
export function followView(nav: PageNav | null, icon?: IconName): SwitchView {
  const base = { tone: null, label: SWITCH_LABEL.page_follow, icon: icon ?? SWITCH_ICON.page_follow };
  if (!nav) return { face: { ...base, look: 'plain', word: '' }, reason: 'Only on a screen design', to: null };
  if (!nav.follows) return { face: { ...base, look: 'plain', word: '' }, reason: 'This design does not follow', to: null };
  const on = !nav.held && !nav.paused;
  return { face: { ...base, look: on ? 'on' : 'off', word: nav.held ? 'Off' : nav.paused ? 'Paused' : 'On' }, reason: null, to: !on };
}

/** What each one does, for the editor. */
export const SWITCH_ABOUT: Readonly<Record<SwitchId, string>> = {
  telemetry: "Starts and stops reading the game's live values, for every window.",
  alert_sounds: 'Mutes the alert sounds and brings them back as they were.',
  game_overlay: 'Shows and hides the overlay over the game.',
  stream_overlay: 'Starts and stops the overlay for streaming programs.',
  relay: 'Stops sharing at once. Starting always asks in the app on the PC.',
  page_follow: "Whether this screen's pages change with what you do. For this window only.",
  plugin_bridge: 'The plugin for programs on this PC that read the live values.',
  plugin_joysticks: 'The plugin that keeps your joysticks in their places.',
  plugin_nav: 'The plugin for places, headings and light.',
  plugin_trades: 'The plugin that keeps your trades.',
  plugin_settings_backup: "The plugin that keeps copies of the game's settings.",
  plugin_dumpers: "The plugin that reads community data from Dumper's Repo.",
};
