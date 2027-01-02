/**
 * Two-way buttons: one key for a switch, which shows its state now and whose press does the opposite
 * (docs/plans/specs/v2-panel-designer.md, "Two-way button"). Made of what a panel has already: a
 * `button` with `states`, and a `stack` where the state may be unknown. So a saved design, a paired
 * device, the game overlay and a stream read them like any other. Pure data; node tests
 * (tests/designertwoway.test.ts) hold the table and the game's action list together.
 *
 * - The game reports it (gear, lights, power, ...): the face is the reported state. On its way
 *   ("MOVING") it takes no press.
 * - The game does not report it reliably (doors, door locks, VTOL): the face is what this app itself
 *   last sent from this seat (`control.sent.*`), says so ("Last sent: open") and is never lit. With
 *   nothing sent yet both choices are there, a key each.
 * - Each press sends the action that sets a value, never the game's blind toggle (ESP has no other).
 *   The button's own action, for a state nobody foresaw, is the harmless half.
 */
import type { ButtonEl, ButtonState, Element, Enabled, IconName, Rect, StackEl } from './panel.ts';
import type { Rule } from './rules.ts';

interface Half {
  /** The state's key (the first is the word shown) and any other key that counts as it. */
  keys: readonly [string, ...string[]];
  /** What sets it. */
  action: string;
  icon?: IconName;
}

export interface TwoWay {
  /** The name on the key and in the Designer's list. */
  label: string;
  icon: IconName;
  /** The signal its state is read from. */
  signal: string;
  /** The half drawn lit (where the game confirms it), and the other. */
  on: Half;
  off: Half;
  /** Keys on the way from one to the other. */
  moving?: readonly string[];
  /** The half whose action is harmless: what the key would send in no known state. */
  calm: 'on' | 'off';
  /** The state is what this app last sent, not what the game reports. */
  sent?: true;
}

const ON = (action: string): Half => ({ keys: ['ON'], action });
const OFF = (action: string): Half => ({ keys: ['OFF'], action });

export const TWO_WAY = {
  gear: { label: 'Gear', icon: 'plane-landing', signal: 'control.gear', on: { keys: ['DOWN'], action: 'v_deploy_landing_system' }, off: { keys: ['UP'], action: 'v_retract_landing_system' }, moving: ['DEPLOYING', 'RETRACTING'], calm: 'on' },
  lights: { label: 'Lights', icon: 'lightbulb', signal: 'control.lights', on: ON('v_lights_on'), off: OFF('v_lights_off'), calm: 'on' },
  doors: { label: 'Doors', icon: 'door-open', signal: 'control.sent.doors', on: { keys: ['OPEN'], action: 'v_open_all_doors', icon: 'door-open' }, off: { keys: ['CLOSED'], action: 'v_close_all_doors', icon: 'door-closed' }, calm: 'off', sent: true },
  door_locks: { label: 'Door locks', icon: 'lock', signal: 'control.sent.door_locks', on: { keys: ['UNLOCKED'], action: 'v_unlock_all_doors', icon: 'lock-open' }, off: { keys: ['LOCKED'], action: 'v_lock_all_doors', icon: 'lock' }, calm: 'off', sent: true },
  shields: { label: 'Shields', icon: 'shield', signal: 'control.power.shields', on: ON('v_power_set_shields_on'), off: OFF('v_power_set_shields_off'), calm: 'on' },
  weapons: { label: 'Weapons', icon: 'zap', signal: 'control.power.weapons', on: ON('v_power_set_weapons_on'), off: OFF('v_power_set_weapons_off'), calm: 'on' },
  thrusters: { label: 'Thrusters', icon: 'wind', signal: 'control.power.thrusters', on: ON('v_power_set_thrusters_on'), off: OFF('v_power_set_thrusters_off'), calm: 'on' },
  vtol: { label: 'VTOL', icon: 'arrow-up', signal: 'control.sent.vtol', on: ON('v_vtol_on'), off: OFF('v_vtol_off'), calm: 'on', sent: true },
  g_safe: { label: 'G-safe', icon: 'gauge', signal: 'control.ifcs.g_safe', on: { keys: ['ON', 'ARMED'], action: 'v_ifcs_gsafe_on' }, off: OFF('v_ifcs_gsafe_off'), calm: 'on' },
  coupling: { label: 'Coupling', icon: 'move-3d', signal: 'control.ifcs.decoupled', on: { keys: ['DECOUPLED'], action: 'v_ifcs_vector_decoupling_on' }, off: { keys: ['COUPLED'], action: 'v_ifcs_vector_decoupling_off' }, calm: 'off' },
  gimbals: { label: 'Gimbals', icon: 'locate-fixed', signal: 'control.weapons.gimbals', on: { keys: ['LOCKED'], action: 'v_weapon_gimbals_state_set_locked' }, off: { keys: ['FREE'], action: 'v_weapon_gimbals_state_set_unlocked' }, calm: 'on' },
  // The game has no action that only switches it on or only off; its state is confirmed, so the press is known.
  esp: { label: 'ESP', icon: 'target', signal: 'control.ifcs.esp', on: { keys: ['ON', 'ARMED'], action: 'v_ifcs_toggle_esp' }, off: OFF('v_ifcs_toggle_esp'), calm: 'on' },
  light_amp: { label: 'Light amp', icon: 'eye', signal: 'control.light_amp', on: ON('v_light_amplification_on'), off: OFF('v_light_amplification_off'), calm: 'on' },
} as const satisfies Record<string, TwoWay>;
export type TwoWayId = keyof typeof TWO_WAY;
export const TWO_WAY_IDS = Object.keys(TWO_WAY) as TwoWayId[];

export const IN_SHIP: Enabled = { when: { signal: 'game.in_ship', is: true }, reason: 'Only in a ship' };

const one = (signal: string, keys: readonly string[]): Rule => (keys.length === 1 ? { signal, is: keys[0]! } : { any: keys.map((is) => ({ signal, is })) });

/** The one key: each state's press sends the other half's action. */
function button(t: TwoWay, at: Rect): ButtonEl {
  const state = (half: Half, other: Half, lit: boolean): ButtonState[] =>
    half.keys.map((k) => ({ when: { signal: t.signal, is: k }, label: k, ...(lit ? { look: 'on' as const } : {}), ...(half.icon ? { icon: half.icon } : {}), action: other.action }));
  return {
    kind: 'button',
    at,
    action: t[t.calm].action,
    label: t.label,
    icon: t.icon,
    states: [...state(t.on, t.off, !t.sent), ...state(t.off, t.on, false), ...(t.moving ? [{ when: one(t.signal, t.moving), label: 'MOVING', look: 'moving' as const }] : [])],
    enabled: IN_SHIP,
  };
}

/** How the two keys of an unknown state share the place: beside each other, or one over the other. */
export type Split = 'row' | 'column';

const halves = ([x, y, w, h]: Rect, split: Split): [Rect, Rect] => {
  const row = w < 2 ? false : h < 2 ? true : split === 'row';
  const [a, b] = [Math.floor(w / 2), Math.floor(h / 2)];
  return row ? [[x, y, a, h], [x + a, y, w - a, h]] : [[x, y, w, b], [x, y + b, w, h - b]];
};

/** The two-way button of a switch at `at` (two cells at least for one whose state may be unknown). */
export function twoWay(id: TwoWayId, at: Rect, split: Split = 'row'): Element {
  const t: TwoWay = TWO_WAY[id];
  const key = button(t, at);
  if (!t.sent) return key;
  const [first, second] = halves(at, split);
  const set = (h: Half, r: Rect): ButtonEl => ({ kind: 'button', at: r, action: h.action, ...(h.icon ? { icon: h.icon } : {}), enabled: IN_SHIP });
  const stack: StackEl = { kind: 'stack', at, cases: [{ when: { signal: t.signal, not: 'NONE' }, elements: [key] }], else: [set(t.on, first), set(t.off, second)] };
  return stack;
}

/** What the Designer says under a switch's name. */
export const twoWayHint = (id: TwoWayId): string => {
  const t: TwoWay = TWO_WAY[id];
  const words = `${t.on.keys[0]} / ${t.off.keys[0]}`;
  return t.sent ? `${words}, as last sent from here: the game does not report it` : words;
};
