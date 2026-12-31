/**
 * Built-in panels: controls (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). A pad to
 * press without looking twice: large keys in a fixed order, what is set now as the panel's figure.
 * Read-only data; one author at a time owns this file.
 *
 * - No key has a label of its own: a key whose word is not the action's shows both, on a line more.
 * - `state` is bound where the game confirms it and the words leave room. In the app a key reads its
 *   state from the control states anyway ("Gimbals · LOCKED", "Set Scan, now FLIGHT").
 * - Doors: the game does not report them reliably, so each key says what it does ("Lock doors")
 *   and none is a toggle.
 */
import type { ButtonEl, Element, ReadoutEl, Rect, StepperEl } from '../../panel.ts';
import { panels, pilotSeat } from '../_panels.ts';

type Key = Omit<ButtonEl, 'at'>;
const key = (action: string, icon?: ButtonEl['icon'], state?: string): Key => ({ kind: 'button', action, ...(icon ? { icon } : {}), ...(state ? { state } : {}) });

/** Keys in rows of `cols`, sharing the area evenly (its sides divide by the rows and columns). */
function keys(list: readonly Key[], cols: number, [x, y, w, h]: Rect = [0, 0, 24, 24]): Element[] {
  const cw = w / cols;
  const ch = h / Math.ceil(list.length / cols);
  return list.map((k, i) => ({ ...k, at: [x + (i % cols) * cw, y + Math.floor(i / cols) * ch, cw, ch] }));
}
/** A group's row of three: the third is wider, for the longest words. */
const three = ([a, b, c]: readonly [Key, Key, Key], y: number): Element[] => [
  { ...a, at: [0, y, 8, 6] },
  { ...b, at: [8, y, 7, 6] },
  { ...c, at: [15, y, 9, 6] },
];
/** A key without its icon: in a phone's narrow cell the icon and a second line would push the name out. */
const plain = ({ icon: _, ...k }: Key): Key => k;
/** What the app does, one key each, then the time and the place. */
const HEADER: Element[] = [
  ...(['telemetry', 'alert_sounds', 'game_overlay', 'page_follow', 'relay'] as const).map((s, i): Element => ({ kind: 'app_switch', at: [i * 3, 0, 3, 24], switch: s })),
  { kind: 'clock', at: [15, 0, 3, 24] },
  { kind: 'readout', at: [18, 0, 6, 24], signal: 'pc.place', label: 'Place' },
];
const heading = (text: string, at: Rect): Element => ({ kind: 'text', at, text, role: 'title' });

const gear = key('v_toggle_landing_system', 'arrow-down', 'control.gear');
const lights = key('v_lights', 'flashlight', 'control.lights');
const shields = key('v_power_toggle_shields', 'shield-check', 'control.power.shields');
const weapons = key('v_power_toggle_weapons', 'zap', 'control.power.weapons');
const gsafe = key('v_ifcs_toggle_gforce_safety', 'gauge', 'control.ifcs.g_safe');
const gimbals = key('v_weapon_gimbals_state_toggle', 'locate-fixed');
const decoupled = key('v_ifcs_vector_decoupling_toggle', 'unplug');
const esp = key('v_ifcs_toggle_esp', 'crosshair');
const prox = key('v_ifcs_proximity_assist_toggle', 'circle-dot');
/** The usual ones: landing, power, handling. */
const SWITCHES = [gear, lights, shields, weapons, gsafe, esp, decoupled, prox];

/** In twos; the last row gives its first key the room for "Coupling · DECOUPLED". */
const pairs = (list: readonly Key[], wide: number): Element[] => [...keys(list.slice(0, 6), 2, [0, 0, 24, 18]), { ...list[6]!, at: [0, 18, wide, 6] }, { ...list[7]!, at: [wide, 18, 24 - wide, 6] }];

const nav = key('v_master_mode_set_nav', 'globe');
const scm = key('v_master_mode_set_scm', 'swords');
const ready = key('v_flightready', 'circle-check');
const mode = { kind: 'readout', signal: 'control.master_mode', label: 'Mode now', size: 'l' } satisfies Omit<ReadoutEl, 'at'>;

const seat = { kind: 'readout', signal: 'control.operator_mode', label: 'Mode now', size: 'l' } satisfies Omit<ReadoutEl, 'at'>;
const flight = key('v_set_flight_mode', 'rocket');
const JOBS = [
  key('v_set_guns_mode', 'crosshair'),
  key('v_set_scan_mode', 'scan-search'),
  key('v_set_quantum_mode', 'sparkles'),
  key('v_set_mining_mode', 'pickaxe'),
  key('v_set_salvage_mode', 'hammer'),
  key('v_set_refuel_mode', 'droplets'),
];

const ping = key('v_invoke_ping', 'radio');
const scan = key('v_scanning_trigger_scan', 'scan-search');
const focus = { kind: 'stepper', minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level', label: 'Scan focus' } satisfies Omit<StepperEl, 'at'>;
const hail = key('v_target_hail', 'volume-2');
const atc = key('v_atc_request', 'flag');
const dock = key('v_toggle_docking_request', 'plug');
/** The four of every flight; with room the scan's focus and docking too. */
const CALLS = [ping, scan, hail, atc];
const SCAN_ALL: Element[] = [...keys([ping, scan, hail, atc], 2, [0, 0, 24, 12]), { ...focus, at: [0, 12, 24, 6] }, { ...dock, at: [0, 18, 24, 6] }];

const DOORS = [key('v_open_all_doors'), key('v_close_all_doors'), key('v_unlock_all_doors'), key('v_lock_all_doors')];

export default panels({
  id: 'controls',
  label: 'Controls',
  order: 90,
  panels: {
    // The header row (lib/designer/headers.ts): listed most important first, the last go where a screen is narrow.
    'builtin-header': {
      name: 'Header row: app switches',
      size: { default: [24, 1], min: [12, 1], max: [24, 2] },
      elements: HEADER,
    },
    'builtin-sounds': {
      name: 'Alert sounds',
      title: 'Alert sounds',
      size: { default: [8, 3], min: [7, 3], max: [16, 8] },
      elements: [{ kind: 'sounds', at: [0, 0, 24, 24] }],
    },
    'builtin-gear-lights': {
      name: 'Gear and lights',
      title: 'Gear and lights',
      size: { default: [8, 3], min: [7, 3], max: [16, 8] },
      needs: pilotSeat,
      elements: keys([gear, lights], 2),
      shapes: { tall: { elements: keys([gear, lights], 1) }, column: { elements: keys([gear, lights], 1) } },
    },
    'builtin-modes': {
      name: 'Master mode',
      title: 'Master mode',
      size: { default: [8, 4], min: [8, 4], max: [16, 7] },
      needs: pilotSeat,
      elements: [{ ...mode, at: [0, 0, 24, 9] }, ...keys([nav, scm, ready], 3, [0, 9, 24, 15])],
      shapes: {
        strip: { elements: [{ ...mode, at: [0, 0, 7, 24] }, ...keys([nav, scm], 2, [7, 0, 12, 24]), { ...ready, at: [19, 0, 5, 24] }] },
        tall: { elements: [{ ...mode, size: 'xl', at: [0, 0, 24, 6] }, ...keys([nav, scm, ready].map(plain), 1, [0, 6, 24, 18])] },
        column: { elements: [{ ...mode, size: 'xl', at: [0, 0, 24, 6] }, ...keys([nav, scm, ready].map(plain), 1, [0, 6, 24, 18])] },
      },
    },
    'builtin-operator-modes': {
      name: 'Operator modes',
      title: 'Operator mode',
      size: { default: [14, 7], min: [10, 5], max: [24, 12] },
      needs: pilotSeat,
      elements: [{ ...seat, at: [0, 0, 12, 6] }, { ...flight, at: [12, 0, 12, 6] }, ...keys(JOBS, 2, [0, 6, 24, 18])],
      shapes: {
        strip: { elements: [{ ...seat, at: [0, 0, 6, 12] }, ...keys([flight, ...JOBS.slice(0, 2)], 3, [6, 0, 18, 12]), ...keys(JOBS.slice(2), 4, [0, 12, 24, 12])] },
        desk: { elements: [{ ...seat, size: 'xl', at: [0, 0, 16, 8] }, { ...flight, at: [16, 0, 8, 8] }, ...keys(JOBS, 3, [0, 8, 24, 16])] },
        tall: { elements: [{ ...seat, at: [0, 0, 12, 6] }, { ...plain(flight), at: [12, 0, 12, 6] }, ...keys(JOBS.map(plain), 2, [0, 6, 24, 18])] },
        column: { elements: [{ ...seat, at: [0, 0, 24, 3] }, ...keys([flight, ...JOBS], 1, [0, 3, 24, 21])] },
      },
    },
    'builtin-switches-large': {
      name: 'Ship switches, large',
      title: 'Switches',
      size: { default: [12, 7], min: [12, 6], max: [24, 12] },
      needs: pilotSeat,
      elements: pairs(SWITCHES, 14),
      shapes: {
        strip: { elements: keys(SWITCHES, 4) },
        desk: {
          elements: [
            heading('Landing', [0, 0, 24, 2]),
            ...three([gear, lights, prox], 2),
            heading('Combat', [0, 8, 24, 2]),
            ...three([shields, weapons, gimbals], 10),
            heading('Handling', [0, 16, 24, 2]),
            ...three([gsafe, esp, decoupled], 18),
          ],
        },
        tall: { elements: pairs(SWITCHES.map(plain), 16) },
        column: { elements: keys(SWITCHES, 1) },
      },
    },
    'builtin-switches': {
      name: 'Ship switches',
      title: 'Switches',
      size: { default: [8, 5], min: [8, 3], max: [16, 8] },
      needs: pilotSeat,
      elements: keys(SWITCHES.slice(0, 4), 2),
      shapes: { strip: { elements: keys(SWITCHES.slice(0, 4), 4) }, column: { elements: keys(SWITCHES.slice(0, 4), 1) } },
    },
    'builtin-doors': {
      name: 'Doors',
      title: 'Doors',
      size: { default: [7, 4], min: [6, 4], max: [16, 8] },
      needs: pilotSeat,
      elements: keys(DOORS, 2),
      shapes: { strip: { elements: keys(DOORS, 4) }, tall: { elements: keys(DOORS, 1) }, column: { elements: keys(DOORS, 1) } },
    },
    'builtin-scan-hail': {
      name: 'Scan and hail',
      title: 'Scan and hail',
      size: { default: [8, 6], min: [6, 5], max: [16, 10] },
      needs: pilotSeat,
      elements: keys(CALLS, 2),
      shapes: {
        strip: { elements: keys(CALLS, 4) },
        desk: { elements: SCAN_ALL },
        tall: { elements: keys(CALLS.map(plain), 1) },
        column: { elements: keys(CALLS.map(plain), 1) },
      },
    },
  },
});
