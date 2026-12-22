/**
 * Control sets and the control context (docs/plans/specs/telemetry-interactive-cockpit.md, 2.5).
 * Pure, so node tests can run it (tests/controlsets.test.ts).
 *
 * - `controlContext`: what the player does now, for the quick bar's per-context sets: `foot`
 *   (on foot, EVA); in a seat `mining` / `salvage` (operator mode), `combat` (a gunner seat, or the
 *   guns, missile or turret operator mode), `ground` (a ground vehicle, gravlev, boat), else
 *   `flight` (quantum travel counts as flight). Null with no context (menu, loading, offline).
 * - Sets: Flight, Combat, Ship by the action-state map's group id first
 *   (crates/starorg-telemetry/data/action_state_map.json), then by the game's category for
 *   actions the map does not know; everything is in All. A test fails when a map group is in no
 *   set.
 * - The default quick bars: non-dangerous actions only, each in the map or its stateless list.
 */
import type { TelemetryContext, TelemetrySnapshot } from '../contract/telemetry.ts';

export type ControlContext = 'foot' | 'flight' | 'combat' | 'ground' | 'mining' | 'salvage';
export const CONTROL_CONTEXTS: readonly ControlContext[] = ['foot', 'flight', 'combat', 'ground', 'mining', 'salvage'];

/** The context's word, for the bar's set picker and its "Set for" line. */
export const CONTEXT_WORD: Record<ControlContext | 'default', string> = {
  default: 'Default',
  foot: 'On foot',
  flight: 'Flight',
  combat: 'Combat',
  ground: 'Ground vehicle',
  mining: 'Mining',
  salvage: 'Salvage',
};

const GROUND = new Set(['ground', 'gravlev', 'boat']);
const COMBAT_MODES = new Set(['guns', 'missile', 'turret']);

export function controlContext(context: Pick<TelemetryContext, 'mode' | 'vehicle_type'> | null | undefined, snapshot: Pick<TelemetrySnapshot, 'actor' | 'ship'> | null | undefined): ControlContext | null {
  if (!context) return null;
  switch (context.mode) {
    case 'onfoot':
    case 'eva':
      return 'foot';
    case 'pilot':
    case 'gunner':
    case 'crew': {
      const op = snapshot?.actor?.operator_mode?.toLowerCase() ?? '';
      if (op === 'mining' || op === 'salvage') return op;
      if (context.mode === 'gunner' || COMBAT_MODES.has(op)) return 'combat';
      const kind = (context.vehicle_type ?? snapshot?.ship?.vehicle_type ?? '').toLowerCase();
      return GROUND.has(kind) ? 'ground' : 'flight';
    }
    default:
      return null;
  }
}

export type ControlSetId = 'flight' | 'combat' | 'ship' | 'all';
export const CONTROL_SETS: readonly ControlSetId[] = ['flight', 'combat', 'ship', 'all'];
export const SET_WORD: Record<ControlSetId, string> = { flight: 'Flight', combat: 'Combat', ship: 'Ship', all: 'All' };

/** Set membership by the action-state map's group id (spec 2.5). */
export const SET_GROUPS: Record<Exclude<ControlSetId, 'all'>, readonly string[]> = {
  flight: ['gear', 'vtol', 'transform', 'gsafe', 'esp', 'prox', 'decoupled', 'speed_limiter', 'gravity_comp', 'stability', 'ifcs_core', 'wind_comp', 'command', 'master', 'qdrive', 'gmeter', 'light_amp', 'adv_hud', 'lights'],
  combat: ['master', 'gimbals', 'magnified_ui', 'stagger', 'pip_fade', 'prec_lines', 'pip_lag', 'pip_single', 'operator_guns', 'power_weapons', 'power_shields', 'radar'],
  ship: ['power', 'power_shields', 'power_thrusters', 'power_weapons', 'doors', 'door_locks', 'lights', 'operator'],
};

/** Then the game's category, for actions the map does not know. */
export const SET_CATEGORIES: Record<Exclude<ControlSetId, 'all'>, readonly string[]> = {
  flight: ['spaceship_movement', 'spaceship_quantum', 'spaceship_hud', 'lights_controller'],
  combat: ['spaceship_weapons', 'spaceship_radar'],
  ship: ['spaceship_power', 'spaceship_general', 'spaceship_operator_modes'],
};

/** The sets an action is in: by its map group when it has one, else by its category; always All. */
export function setsOf(group: string | null | undefined, category: string): ControlSetId[] {
  const out: ControlSetId[] = [];
  for (const s of ['flight', 'combat', 'ship'] as const) {
    const hit = group ? SET_GROUPS[s].includes(group) : SET_CATEGORIES[s].includes(category);
    if (hit) out.push(s);
  }
  out.push('all');
  return out;
}

/** Categories the table does not know (dev-only count on the editor, to extend it from real play). */
export function unknownCategories(actions: readonly { category: string }[]): string[] {
  const known = new Set(Object.values(SET_CATEGORIES).flat());
  return [...new Set(actions.map((a) => a.category).filter((c) => !known.has(c)))].sort();
}

/**
 * The map's "set" actions (`active_when`): one button each in a segmented row, the active one
 * lit (NAV / SCM, the operator modes). Kept equal to the map by tests/controlsets.test.ts.
 */
export const SET_ACTIONS: Record<string, readonly string[]> = {
  master: ['v_master_mode_set_nav', 'v_master_mode_set_scm'],
  operator: ['v_set_flight_mode', 'v_set_mining_mode', 'v_set_salvage_mode', 'v_set_refuel_mode', 'v_set_scan_mode', 'v_set_quantum_mode'],
};

/** A set action's word in its segmented row. */
export const SET_WORD_OF: Record<string, string> = {
  v_master_mode_set_nav: 'NAV',
  v_master_mode_set_scm: 'SCM',
  v_set_flight_mode: 'Flight',
  v_set_mining_mode: 'Mining',
  v_set_salvage_mode: 'Salvage',
  v_set_refuel_mode: 'Refuel',
  v_set_scan_mode: 'Scan',
  v_set_quantum_mode: 'Quantum',
};

/** The segmented-row group of a set action, or null. */
export function setGroupOf(action: string): string | null {
  for (const [g, ids] of Object.entries(SET_ACTIONS)) if (ids.includes(action)) return g;
  return null;
}

/** One cell of a row of buttons: a single action, or a segmented row of set actions. */
export type ButtonCell = { kind: 'one'; action: string } | { kind: 'row'; group: string; actions: string[] };

/**
 * Actions in order as cells: the set actions of one group gather into one segmented row at the
 * place of the first of them; everything else stays a single button.
 */
export function cellsOf(actions: readonly string[]): ButtonCell[] {
  const out: ButtonCell[] = [];
  const rows = new Map<string, Extract<ButtonCell, { kind: 'row' }>>();
  for (const a of actions) {
    const g = setGroupOf(a);
    if (!g) {
      out.push({ kind: 'one', action: a });
      continue;
    }
    const row = rows.get(g);
    if (row) {
      if (!row.actions.includes(a)) row.actions.push(a);
      continue;
    }
    const cell = { kind: 'row' as const, group: g, actions: [a] };
    rows.set(g, cell);
    out.push(cell);
  }
  // A row of one is just a button.
  return out.map((c) => (c.kind === 'row' && c.actions.length === 1 ? { kind: 'one', action: c.actions[0]! } : c));
}

// ---- The set the bar shows ---------------------------------------------------------------------

/** A context change waits until the bar was left alone this long: a set never changes under a finger. */
export const BAR_IDLE_MS = 10_000;

/**
 * How long the bar waits before it shows the set for `want` (QuickBar.svelte): null when it shows
 * it already, 0 for at once (the first time, or untouched for BAR_IDLE_MS), else the rest of the
 * idle time counted from the latest touch. Every touch moves `touchedAt`, so the wait starts over.
 */
export function setSwitchWait(o: { want: ControlContext | null; shown: ControlContext | null; touchedAt: number; now: number; first: boolean }): number | null {
  if (!o.first && o.want === o.shown) return null;
  if (o.first) return 0;
  return Math.max(0, o.touchedAt + BAR_IDLE_MS - o.now);
}

// ---- Default quick bars ------------------------------------------------------------------------

export type BarSetId = 'default' | ControlContext;
export const BAR_SETS: readonly BarSetId[] = ['default', ...CONTROL_CONTEXTS];
export const BAR_MAX = 16;

const FLIGHT_DEFAULT = [
  'v_master_mode_set_nav',
  'v_master_mode_set_scm',
  'v_set_flight_mode',
  'v_set_guns_mode',
  'v_set_quantum_mode',
  'v_set_scan_mode',
  'v_toggle_landing_system',
  'v_lights',
  'v_toggle_all_doors',
  'v_toggle_all_doorlocks',
  'v_power_toggle_shields',
  'v_power_toggle_weapons',
  'v_weapon_gimbals_state_toggle',
  'v_flightready',
];

/**
 * The built-in sets (spec 2.2): only non-dangerous actions, only ids of the map or its stateless
 * list. A set the bar has none for shows `default`. An id the game does not list now is skipped
 * when the bar draws, and kept in the set.
 */
export const DEFAULT_SETS: Readonly<Partial<Record<BarSetId, readonly string[]>>> = {
  default: FLIGHT_DEFAULT,
  flight: FLIGHT_DEFAULT,
  // On foot: the on-foot actions the map lists (no ship buttons, which read NO SHIP there).
  foot: ['toggle_flashlight', 'mobiglas', 'v_starmap', 'visor_wipe'],
  combat: ['v_set_guns_mode', 'v_set_flight_mode', 'v_weapon_gimbals_state_toggle', 'v_power_toggle_weapons', 'v_power_toggle_shields', 'v_master_mode_set_nav', 'v_master_mode_set_scm', 'v_weapon_pip_toggle_lead_lag', 'v_weapon_staggered_fire_toggle', 'v_invoke_ping', 'v_lights'],
  ground: ['v_lights', 'v_toggle_all_doors', 'v_toggle_all_doorlocks', 'v_power_toggle_shields', 'v_power_toggle_weapons', 'v_flightready'],
  mining: ['v_set_mining_mode', 'v_set_flight_mode', 'v_set_scan_mode', 'v_lights', 'v_toggle_landing_system', 'v_power_toggle_shields'],
  salvage: ['v_set_salvage_mode', 'v_set_flight_mode', 'v_set_scan_mode', 'v_lights', 'v_toggle_landing_system', 'v_power_toggle_shields'],
};
