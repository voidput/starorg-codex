/**
 * The `app_switch` element: one part of the app on or off from a cockpit
 * (docs/plans/specs/cockpit-controls.md, 1). The app's windows offer the switches here
 * (lib/stores/appSwitches.svelte.ts); a paired device, a stream, the overlay over the game and the
 * designer's drawings have none, so there the element only says that it is set on the PC. What is
 * shown is what the app reports, never what was tapped. Pure, node tests (tests/appswitches.test.ts).
 */
import type { AppSwitchId, AppSwitchPhase, AppSwitchState } from '../contract/appSwitches.ts';
import { SWITCH_IDS, type SwitchId } from './switchIds.ts';
import { walk, type IconName, type Panel } from './panel.ts';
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
export const NOT_KNOWN = 'Not known now';

/** Nothing could be read: every switch, with its state not known. Never "not in this version", which only an answer can say. */
export const unknownStates = (): AppSwitchState[] =>
  SWITCH_IDS.flatMap((id) => (id === 'page_follow' ? [] : [{ id, name: SWITCH_LABEL[id], on: null, phase: null, available: false, reason: NOT_KNOWN, asks: false }]));

/** On, and not working: the player's switch stays "on", so it can be switched off. */
export const PHASE_WORD: Readonly<Record<AppSwitchPhase, string>> = { waiting: 'On, waiting', not_connected: 'On, not connected', failed: 'On, failed' };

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
  /** What the app reports, on its way too; null: not known, or no switch here. */
  on: boolean | null;
  /** Why it cannot be pressed; null: it can. */
  reason: string | null;
  /** What a press asks for; null with nothing to press. */
  to: boolean | null;
}

const words = (on: boolean | null, asks: boolean): string => (on === null ? '' : on ? 'On' : asks ? 'Off, asks first' : 'Off');

/** One of the app's switches as it is drawn. `states` null: not answered yet; `hosted` false: not on the PC. */
export function switchView(id: SwitchId, states: readonly AppSwitchState[] | null, hosted: boolean, busy = false, icon?: IconName): SwitchView {
  const s = states?.find((x) => x.id === id) ?? null;
  const base = { tone: null as KeyFaceView['tone'], label: s?.name ?? SWITCH_LABEL[id], icon: icon ?? SWITCH_ICON[id] };
  const still = (reason: string | null, look: KeyFaceView['look'] = 'plain', word = '', on: boolean | null = null): SwitchView => ({ face: { ...base, look, word }, on, reason, to: null });
  // In sight, not only in a tooltip: a phone has none.
  if (!hosted) return still(NO_SWITCH_HOST, 'plain', NO_SWITCH_HOST);
  if (!states) return still(null, 'unknown');
  if (!s) return still(NOT_IN_VERSION);
  if (busy) return still(null, 'moving', words(s.on, false), s.on);
  const look = s.on === null ? 'unknown' : s.on ? 'on' : 'off';
  if (!s.available || s.on === null) return still(s.reason ?? NOT_KNOWN, look, words(s.on, false), s.on);
  // Not the plain lit face: an outline, and the caution mark when it failed.
  const phase = s.on ? (s.phase ?? null) : null;
  if (phase) return { face: { ...base, tone: phase === 'failed' ? 'warn' : null, look: 'moving', word: PHASE_WORD[phase] ?? 'On' }, on: true, reason: null, to: false };
  return { face: { ...base, look, word: words(s.on, s.asks) }, on: s.on, reason: null, to: !s.on };
}

/** "Page follow": whether the pages of this screen follow what the player does. It works wherever pages do. */
export function followView(nav: PageNav | null, icon?: IconName): SwitchView {
  const base = { tone: null, label: SWITCH_LABEL.page_follow, icon: icon ?? SWITCH_ICON.page_follow };
  if (!nav) return { face: { ...base, look: 'plain', word: '' }, on: null, reason: 'Only on a screen design', to: null };
  if (!nav.follows) return { face: { ...base, look: 'plain', word: '' }, on: null, reason: 'This design does not follow', to: null };
  const on = !nav.held && !nav.paused;
  return { face: { ...base, look: on ? 'on' : 'off', word: nav.held ? 'Off' : nav.paused ? 'Paused' : 'On' }, on, reason: null, to: !on };
}

/** What each one does, for the editor. */
export const SWITCH_ABOUT: Readonly<Record<SwitchId, string>> = {
  telemetry: "Starts and stops reading the game's live values, for every window.",
  alert_sounds: 'Mutes the alert sounds and brings them back as they were.',
  game_overlay: 'Shows and hides the overlay over the game.',
  stream_overlay: 'Stops the overlay for streaming programs at once. Starting always asks in the app on the PC.',
  relay: 'Stops sharing at once. Starting always asks in the app on the PC.',
  page_follow: "Whether this screen's pages change with what you do. For this window only.",
  plugin_bridge: 'The plugin that lets programs on this PC read the live values. Turning it on always asks in the app on the PC.',
  plugin_joysticks: 'The plugin that keeps your joysticks in their places.',
  plugin_nav: 'The plugin for places, headings and light.',
  plugin_trades: 'The plugin that keeps your trades.',
  plugin_settings_backup: "The plugin that keeps copies of the game's settings.",
  plugin_dumpers: "The plugin that uploads the blueprints you own to your Dumper's Repo account. Turning it on always asks in the app on the PC.",
};

/** The parts of the app a panel's switches turn on and off, each once: in every arrangement and in stacks. */
export function switchesOf(panel: Panel): SwitchId[] {
  const out = new Set<SwitchId>();
  for (const a of [panel, ...Object.values(panel.shapes ?? {})]) walk(a?.elements ?? [], '', (e) => {
    if (e.kind === 'app_switch') out.add(e.switch);
  });
  return [...out];
}

/** An import's review: what the switches of a panel somebody else made turn on and off. */
export const switchLine = (ids: readonly SwitchId[]): string => `Turns on and off in the app: ${ids.map((id) => SWITCH_LABEL[id]).join(', ')}.`;
