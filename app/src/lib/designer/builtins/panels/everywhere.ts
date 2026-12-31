/**
 * Built-in panels made for the design Everywhere (docs/plans/specs/cockpit-controls.md, "Indicators
 * that press"): the only ready-made ones whose indicators are pressed. No other ready-made design may
 * place one that presses: a cockpit in use gains no live control in an update (tests/designerpress.test.ts).
 *
 * - Nothing here is dangerous. Shields and weapons: a tap switches on, a hold off, so a hand that
 *   brushes the screen never drops them. NAV and scan are held too: they take the guns' place.
 * - The colour is only what the game reports; a press never lights a lamp.
 * Read-only data; one author at a time owns this file.
 */
import type { Element, LampItem, LampsEl } from '../../panel.ts';
import { gunSeat, panels, pilotSeat } from '../_panels.ts';

const ON_OFF = { ON: 'On', OFF: 'Off' };
const MODES = { NONE: 'None', FLIGHT: 'Flight', GUNS: 'Guns', TURRET: 'Turret', MISSILE: 'Missile', SCAN: 'Scan', MINING: 'Mining', QUANTUM: 'Quantum', REFUEL: 'Refuel', SALVAGE: 'Salvage' };

/** In the order a flight needs them, two rows of four. */
const SHIP: LampItem[] = [
  { signal: 'control.gear', label: 'Gear', map: { UP: 'Up', DEPLOYING: 'Moving', DOWN: 'Down', RETRACTING: 'Moving' }, press: { tap: 'v_toggle_landing_system' } },
  { signal: 'control.lights', label: 'Lights', map: ON_OFF, press: { tap: 'v_lights' } },
  { signal: 'control.master_mode', label: 'Mode', map: { NAV: 'NAV', SCM: 'SCM', STEALTH: 'Stealth' }, press: { tap: 'v_master_mode_set_scm', hold: 'v_master_mode_set_nav' } },
  { signal: 'control.operator_mode', label: 'Op mode', map: MODES, press: { tap: 'v_set_flight_mode', hold: 'v_set_quantum_mode' } },
  { signal: 'control.power.shields', label: 'Shields', map: ON_OFF, press: { tap: 'v_power_set_shields_on', hold: 'v_power_set_shields_off' } },
  { signal: 'control.power.weapons', label: 'Weapons', map: ON_OFF, press: { tap: 'v_power_set_weapons_on', hold: 'v_power_set_weapons_off' } },
  { signal: 'control.ifcs.decoupled', label: 'Flight', map: { COUPLED: 'Coupled', DECOUPLED: 'Decoupled' }, press: { tap: 'v_ifcs_vector_decoupling_toggle' } },
  { signal: 'control.ifcs.esp', label: 'ESP', map: { ON: 'On', ARMED: 'Armed', OFF: 'Off' }, press: { tap: 'v_ifcs_toggle_esp' } },
];
/** A turret's own: the weapons' power is the pilot's, so it is only read. */
const TURRET: LampItem[] = [
  { signal: 'control.weapons.gimbals', label: 'Gimbals', map: { FREE: 'Free', LOCKED: 'Locked' }, press: { tap: 'v_weapon_gimbals_state_toggle' } },
  { signal: 'control.weapons.pip_lag', label: 'Pip', map: { LEAD: 'Lead', LAG: 'Lag' }, press: { tap: 'v_weapon_pip_toggle_lead_lag' } },
  { signal: 'control.operator_mode', label: 'Op mode', map: MODES, press: { tap: 'v_set_guns_mode', hold: 'v_set_scan_mode' } },
  { signal: 'control.power.weapons', label: 'Weapons', map: ON_OFF },
];
const lamps = (items: LampItem[], columns: number): { elements: LampsEl[] } => ({ elements: [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'xl', columns, items }] });

/** The pages always one press away; the longest name has the widest key. */
const ALWAYS: Element[] = ([['Missions', 0, 6], ['Stats', 6, 4], ['Team', 10, 4], ['Timers', 14, 5], ['Session', 19, 5]] as const).map(([name, x, w]) => ({ kind: 'page', at: [x, 0, w, 24], go: 'named', page: name, label: name }));

export default panels({
  id: 'everywhere',
  label: 'Everywhere',
  order: 97,
  panels: {
    'builtin-press-ship': {
      name: 'Ship indicators that press',
      title: 'Ship: tap or hold',
      size: { default: [13, 4], min: [12, 4], max: [24, 8] },
      needs: pilotSeat,
      ...lamps(SHIP, 4),
      shapes: { tall: lamps(SHIP, 2), column: lamps(SHIP, 1) },
    },
    'builtin-press-turret': {
      name: 'Turret indicators that press',
      title: 'Turret: tap or hold',
      size: { default: [12, 5], min: [11, 4], max: [24, 8] },
      needs: gunSeat,
      ...lamps(TURRET, 2),
      shapes: { strip: lamps(TURRET, 4), column: lamps(TURRET, 1) },
    },
    'builtin-always-pages': {
      name: 'Keys to the shared pages',
      size: { default: [24, 1], min: [24, 1], max: [24, 3] },
      elements: ALWAYS,
    },
  },
});
