/**
 * Which panel keys are held instead of tapped (docs/plans/specs/v2-panel-designer.md, "Hold to
 * switch off"). Derived from the action a press would send and, for a toggle, the state the game
 * reports: nobody sets it. Pure; node tests (tests/offhold.test.ts).
 *
 * The rule is the Cockpit page's own (Shields and G-safe there: a tap switches on, a 0.6 s hold
 * switches off): shields, weapons and G-safe off, doors open, doors and ports unlocked. A toggle is
 * held unless the game confirms that a press goes the harmless way, so a tap never does the risky
 * half. Ship and thruster power off are not here: they are dangerous (Rust `trigger::DANGEROUS`)
 * and already ask first on the PC and never press from a device. The gear is a plain tap on the
 * Cockpit page, so it is one here too.
 */
import type { TelemetryControlState } from '../contract/telemetry.ts';

interface Guard {
  /** The action that only does the risky thing. */
  set?: string;
  toggle?: string;
  /** The reported state in which the toggle does the harmless thing. */
  harmlessWhen: boolean | null;
  /** What the hold does, after "Hold to". */
  does: string;
  /** The same for a toggle whose state the game does not confirm. */
  either: string;
}

const GUARDS: readonly Guard[] = [
  { set: 'v_power_set_shields_off', toggle: 'v_power_toggle_shields', harmlessWhen: false, does: 'switch off', either: 'switch' },
  { set: 'v_power_set_weapons_off', toggle: 'v_power_toggle_weapons', harmlessWhen: false, does: 'switch off', either: 'switch' },
  { set: 'v_ifcs_gsafe_off', toggle: 'v_ifcs_toggle_gforce_safety', harmlessWhen: false, does: 'switch off', either: 'switch' },
  { set: 'v_open_all_doors', toggle: 'v_toggle_all_doors', harmlessWhen: true, does: 'open', either: 'open or close' },
  { set: 'v_unlock_all_doors', toggle: 'v_toggle_all_doorlocks', harmlessWhen: false, does: 'unlock', either: 'lock or unlock' },
  { set: 'v_unlock_all_ports', toggle: 'v_toggle_all_portlocks', harmlessWhen: null, does: 'unlock', either: 'lock or unlock' },
];

/** Every action that can be held (the tests check that the game's action list knows them). */
export const OFF_HOLD_ACTIONS: readonly string[] = GUARDS.flatMap((g) => [g.set, g.toggle]).filter((a): a is string => !!a);

/**
 * What a hold on the key of `action` does ("switch off", "open", "unlock"); null: a plain tap.
 * `c`: the action's control state now; a state the game does not confirm counts as not known.
 */
export function offHold(action: string, c?: Pick<TelemetryControlState, 'on' | 'verified' | 'available'>): string | null {
  const g = GUARDS.find((x) => x.set === action || x.toggle === action);
  if (!g) return null;
  if (g.set === action) return g.does;
  const on = c && c.available && c.verified ? c.on : null;
  if (on === null || g.harmlessWhen === null) return g.either;
  // A port or door lock's "on" is locked: its toggle is harmless while unlocked.
  return on === g.harmlessWhen ? null : g.does;
}
