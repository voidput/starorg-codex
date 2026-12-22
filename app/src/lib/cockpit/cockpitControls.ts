/**
 * What the cockpit's elements press (docs/plans/specs/telemetry-interactive-cockpit.md,
 * stage 1.5): a lamp, a gauge, a pill or a warning that owns a switch presses its action
 * directly. Pure, so node tests run it (tests/cockpitcontrols.test.ts), which keeps the table
 * equal to the action-state map (crates/starorg-telemetry/data/action_state_map.json: groups,
 * actions, `verified`) and to the Rust `DANGEROUS` list (crates/starorg-telemetry/src/trigger.rs).
 *
 * - The action: the set action for the opposite of the current state ("on" while off); the
 *   toggle when that set action is not listed by the game now or the state is unknown. So
 *   switching power or thrusters on is a plain tap (`v_power_set_on` is not dangerous); only the
 *   off and toggle actions arm. Unverified groups (PWR, PROX, RADR, QDRV) choose the same way,
 *   but never claim a state: their badge shows no state word (the mark alone), never ON or OFF.
 * - Shields and G-safe: a tap switches on, a 600 ms hold switches off (`tap_on_hold_off`), so a
 *   hand brushing the shield gauge never drops the shields. While on, a tap sends nothing.
 * - The press: `arm` for a dangerous action (hold 1 s, release to send, confirmed), `holdable`
 *   for an action the game lists as holdable (the held time is sent), else `tap`
 *   (lib/cockpit/hold.ts). A device (`remote`) never gets a dangerous press nor a hold: its
 *   holdables are taps, its dangerous ones read "On the PC only".
 * - COOL, HIT and MISL own no action: plain lenses.
 */
import type { TelemetryControlState } from '../contract/telemetry.ts';
import type { ActionsReady } from '../remote/actions.ts';
import { NOTE_TEXT, type HoldMode, type HoldSend } from './hold.ts';
import { readyWord } from './press.ts';

export type CockpitControl = 'lights' | 'gear' | 'mode_nav' | 'mode_scm' | 'shields' | 'weapons' | 'thrusters' | 'power' | 'gsafe' | 'gpeak' | 'prox' | 'radar' | 'qdrive';

export interface ControlSpec {
  /** The action-state map's group. */
  group: string;
  /** The map's `verified` (kept equal by the test); a state is claimed only when this and the
   *  frame's own `verified` are both true. */
  verified: boolean;
  /** A two-state switch: its toggle and set actions. */
  toggle?: string;
  on?: string;
  off?: string;
  /** A single action (a set action of a segmented row, a show action). */
  fixed?: string;
  /** Tap on, 600 ms hold off. */
  offByHold?: boolean;
  /** A one-shot action's badge word (it has no on or off): what a press does. */
  word?: string;
}

export const COCKPIT_CONTROLS: Record<CockpitControl, ControlSpec> = {
  lights: { group: 'lights', verified: true, toggle: 'v_lights', on: 'v_lights_on', off: 'v_lights_off' },
  gear: { group: 'gear', verified: true, toggle: 'v_toggle_landing_system', on: 'v_deploy_landing_system', off: 'v_retract_landing_system' },
  mode_nav: { group: 'master', verified: true, fixed: 'v_master_mode_set_nav' },
  mode_scm: { group: 'master', verified: true, fixed: 'v_master_mode_set_scm' },
  shields: { group: 'power_shields', verified: true, toggle: 'v_power_toggle_shields', on: 'v_power_set_shields_on', off: 'v_power_set_shields_off', offByHold: true },
  weapons: { group: 'power_weapons', verified: true, toggle: 'v_power_toggle_weapons', on: 'v_power_set_weapons_on', off: 'v_power_set_weapons_off' },
  thrusters: { group: 'power_thrusters', verified: true, toggle: 'v_power_toggle_thrusters', on: 'v_power_set_thrusters_on', off: 'v_power_set_thrusters_off' },
  power: { group: 'power', verified: false, toggle: 'v_power_toggle', on: 'v_power_set_on', off: 'v_power_set_off' },
  gsafe: { group: 'gsafe', verified: true, toggle: 'v_ifcs_toggle_gforce_safety', on: 'v_ifcs_gsafe_on', off: 'v_ifcs_gsafe_off', offByHold: true },
  gpeak: { group: 'gmeter', verified: true, fixed: 'v_ifcs_reset_gmeter_max' },
  prox: { group: 'prox', verified: false, toggle: 'v_ifcs_proximity_assist_toggle', on: 'v_ifcs_proximity_assist_on', off: 'v_ifcs_proximity_assist_off' },
  radar: { group: 'radar', verified: false, fixed: 'v_invoke_ping', word: 'PING' },
  qdrive: { group: 'qdrive', verified: false, fixed: 'v_toggle_qdrive_engagement' },
};

/** The lamps by annunciator key (lib/telemetry.ts `LAMP_KEYS`): the control each presses, null
 *  for a plain lens. */
export const LAMP_CONTROL: Record<string, CockpitControl | null> = {
  pwr: 'power',
  wpn: 'weapons',
  thr: 'thrusters',
  shld: 'shields',
  cool: null,
  qdrv: 'qdrive',
  radr: 'radar',
  prox: 'prox',
  hit: null,
  misl: null,
};

/**
 * The cockpit's actions that are dangerous (the Rust `DANGEROUS` list, kept equal by the test).
 * A press uses these together with the list's own (`confirm`, a device's `pc_only`), so a
 * cockpit action never presses without arming even before the list is read.
 */
export const COCKPIT_DANGEROUS: readonly string[] = ['v_power_toggle', 'v_power_set_off', 'v_power_toggle_thrusters', 'v_power_set_thrusters_off', 'v_toggle_qdrive_engagement'];

/** Every action the table names. */
export function cockpitActions(spec: ControlSpec): string[] {
  return [spec.toggle, spec.on, spec.off, spec.fixed].filter((a): a is string => !!a);
}

/** The group's state as on or off, null when unknown (no reading, not available, a value). */
function stateOf(c: TelemetryControlState | undefined): boolean | null {
  return c && c.available && c.on !== null ? c.on : null;
}

/**
 * The action a tap sends: the set action for the opposite of `on` when listed, else the toggle
 * when listed, else null. A single action: itself when listed.
 */
export function chooseAction(spec: ControlSpec, on: boolean | null, listed: (a: string) => boolean): string | null {
  if (spec.fixed) return listed(spec.fixed) ? spec.fixed : null;
  const set = on === null ? undefined : on ? spec.off : spec.on;
  if (set && listed(set)) return set;
  return spec.toggle && listed(spec.toggle) ? spec.toggle : null;
}

export interface CockpitInput {
  /** The control state of an action (controls.index.byAction). */
  control: (action: string) => TelemetryControlState | undefined;
  /** The game lists the action now (a device: the PC offers it). */
  listed: (action: string) => boolean;
  /** The list's dangerous (`confirm`) and, on a device, `pc_only` names. */
  dangerous: readonly string[];
  pcOnly?: readonly string[];
  /** The list's holdable names (the PC only). */
  holdable?: readonly string[];
  kind: 'local' | 'remote';
}

export interface CockpitChoice {
  control: CockpitControl;
  /** What a tap (or a release) sends; null: nothing (not listed, or Shields already on). */
  tap: string | null;
  /** Tap on, hold off: what the hold sends; null otherwise or when not listed. */
  off: string | null;
  mode: HoldMode;
  /** The tap action is dangerous (arms on the PC, "On the PC only" on a device). */
  dangerous: boolean;
  /** The PC only: dangerous or named so for a device. */
  pcOnly: boolean;
  /** The claimed state, verified groups only; null: unknown, or never claimed. */
  claim: 'on' | 'off' | null;
  /** `aria-pressed`: verified two-state switches only. */
  pressed: boolean | null;
  /** The badge CockpitButton draws: a one-shot action's word (PING; QDRV none: its triangle says it arms), else the state
   *  word (ON, OFF: verified only), none (a state the game does not confirm), "–" (not reported). */
  badge: string;
  unverified: boolean;
  /** Landing gear on its way (DEPLOYING, RETRACTING): shown as busy. */
  moving: boolean;
  /** The control state the choice read (for the press book). */
  state: TelemetryControlState | undefined;
}

/** What an element presses now and how. */
export function cockpitChoice(control: CockpitControl, i: CockpitInput): CockpitChoice {
  const spec = COCKPIT_CONTROLS[control];
  const acts = cockpitActions(spec);
  const c = acts.map(i.control).find((x) => !!x);
  const on = stateOf(c);
  const verified = spec.verified && !!c?.verified;
  const isDangerous = (a: string | null) => !!a && (COCKPIT_DANGEROUS.includes(a) || i.dangerous.includes(a));
  const isPcOnly = (a: string | null) => !!a && i.kind === 'remote' && (isDangerous(a) || !!i.pcOnly?.includes(a));
  let tap: string | null;
  let off: string | null = null;
  if (spec.offByHold) {
    // A tap only switches on: the on action, or the toggle while surely off; nothing while on.
    tap = on === true ? null : spec.on && i.listed(spec.on) ? spec.on : on === false && spec.toggle && i.listed(spec.toggle) ? spec.toggle : null;
    // The hold only switches off: the off action, or the toggle while surely on.
    off = on === false ? null : spec.off && i.listed(spec.off) ? spec.off : on === true && spec.toggle && i.listed(spec.toggle) ? spec.toggle : null;
  } else {
    tap = chooseAction(spec, on, i.listed);
  }
  const dangerous = isDangerous(tap) || isDangerous(off);
  const holdable = i.kind === 'local' && !!tap && !!i.holdable?.includes(tap);
  const mode: HoldMode = i.kind === 'remote' ? (spec.offByHold && !isDangerous(off) ? 'tap_on_hold_off' : 'tap') : isDangerous(tap) ? 'arm' : spec.offByHold ? 'tap_on_hold_off' : holdable ? 'holdable' : 'tap';
  const twoState = !spec.fixed;
  const claim = verified && on !== null && twoState ? (on ? 'on' : 'off') : null;
  return {
    control,
    tap,
    off: i.kind === 'remote' && isDangerous(off) ? null : off,
    mode,
    dangerous,
    pcOnly: isPcOnly(tap),
    claim,
    pressed: claim === null ? null : claim === 'on',
    // No state word where the game does not confirm it (an unverified group): the mark alone.
    badge: spec.fixed ? (spec.word ?? '') : !c || !c.available ? '–' : !verified ? '' : claim === 'on' ? 'ON' : claim === 'off' ? 'OFF' : '–',
    unverified: !verified,
    moving: spec.group === 'gear' && !!c?.available && (c.text === 'DEPLOYING' || c.text === 'RETRACTING'),
    state: c,
  };
}

export interface PressableInput {
  /** A replay plays: nothing presses. */
  replay: boolean;
  /** A frame exists. */
  data: boolean;
  /** No frame for over 3 s (`controls.states.stale`). */
  stale: boolean;
  /** The display is away (its away screen). */
  away: boolean;
  ready: ActionsReady;
  kind: 'local' | 'remote';
  choice: Pick<CockpitChoice, 'tap' | 'off' | 'pcOnly'>;
}

/** Why the window's cockpit controls cannot press now (the same for all of them); null: they can. */
export function windowReason(i: Omit<PressableInput, 'choice'>): string | null {
  if (i.replay) return 'Replay';
  if (!i.data) return 'No data';
  if (i.stale) return 'Link stale';
  if (i.away) return 'Away';
  return readyWord(i.ready, i.kind);
}

/**
 * Whether the element can be pressed now: null, or the reason as text on the control. The
 * window's reasons first (Replay, No data, Link stale, Away), then "On the PC only" (a device:
 * a dangerous action, whatever the readiness, as press.ts `buttonView`), then the readiness
 * ("Game actions off"...), then "Not available now" (the game does not list it now).
 */
export function pressable(i: PressableInput): string | null {
  const w = i.replay || !i.data || i.stale || i.away ? windowReason(i) : null;
  if (w) return w;
  if (i.kind === 'remote' && i.choice.pcOnly) return 'On the PC only';
  const r = readyWord(i.ready, i.kind);
  if (r) return r;
  if (!i.choice.tap && !i.choice.off) return 'Not available now';
  return null;
}

/** What a released (or clicked) press calls on the store (lib/cockpit/cockpitPress.svelte.ts). */
export interface PressPlan {
  /** `tap`: controls.tap (with `holdMs` for a hold); `arm`: controls.arm (confirmed); null: nothing. */
  call: 'tap' | 'arm' | null;
  action: string | null;
  holdMs: number | null;
  /** Words for the cockpit's status, when nothing is sent. */
  say: string | null;
  /** A short word on the control for a moment, when nothing is sent ("HOLD = OFF", "NOT SENT"). */
  hint: string | null;
}

const NOTHING: PressPlan = { call: null, action: null, holdMs: null, say: null, hint: null };

/**
 * What a press sends (pure, so tests/cockpitcontrols.test.ts runs it). Nothing while the control
 * cannot be pressed or waits. `pin`: the choice at the press (pointer or key down); the action of
 * the release must still be the one pressed, or nothing is sent ("Cancelled"): a state, a ship or
 * a failed read that moved the choice mid-hold never sends another action, the opposite one
 * included. An assistive click has no pin (nothing was held): the choice now.
 * - `tap`: the tap action; tap on, hold off with nothing to switch on: says how to switch it off.
 * - `hold`: the tap action with the held time (the store sends it for holdable actions only).
 * - `confirmed`: armed and released: the tap action, armed (confirmed, the PC only).
 * - `off`: the hold-for-off action.
 * - `click`: the tap action, else the off action, as a plain tap (the store opens the PC's dialog
 *   for a dangerous one: the non-timed path).
 */
export function cockpitPlan(c: Pick<CockpitChoice, 'tap' | 'off' | 'mode'>, send: HoldSend, o: { disabled: string | null; pending: boolean; pin?: { tap: string | null; off: string | null } | null }): PressPlan {
  if (o.disabled || o.pending) return NOTHING;
  const moved = (now: string | null, then: string | null) => !!o.pin && now !== then;
  const cancelled: PressPlan = { ...NOTHING, say: NOTE_TEXT.cancelled, hint: 'NOT SENT' };
  switch (send.kind) {
    case 'tap':
    case 'hold':
    case 'confirmed': {
      if (moved(c.tap, o.pin?.tap ?? null)) return cancelled;
      if (!c.tap) {
        if (send.kind === 'tap' && c.mode === 'tap_on_hold_off' && c.off) return { ...NOTHING, say: 'Already on. Hold 0.6 seconds to switch off.', hint: 'HOLD = OFF' };
        return NOTHING;
      }
      if (send.kind === 'confirmed') return { ...NOTHING, call: 'arm', action: c.tap };
      return { ...NOTHING, call: 'tap', action: c.tap, holdMs: send.kind === 'hold' ? send.ms : null };
    }
    case 'off':
      if (moved(c.off, o.pin?.off ?? null)) return cancelled;
      return c.off ? { ...NOTHING, call: 'tap', action: c.off } : NOTHING;
    case 'click': {
      const action = c.tap ?? c.off;
      return action ? { ...NOTHING, call: 'tap', action } : NOTHING;
    }
  }
}
