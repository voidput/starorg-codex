/**
 * Built-in panels: wheels (docs/plans/specs/radial-wheel.md). Keys round a ring for a touch screen:
 * the emote wheel (stateless actions, no slice lit) and the ship wheel (each slice lit while the
 * game reports it in force). One press, one action, through the app's gate like every key.
 * The pages wheel and the actions wheel are wheel menus (wheelMenu.ts): slices that open a ring, a
 * page of the design or an everyday action, never a dangerous one or one that has to be held.
 * Read-only data; one author at a time owns this file.
 */
import type { Choice, WheelEl, WheelMenuEl } from '../../panel.ts';
import { panels, pilotSeat } from '../_panels.ts';

const EMOTES: Choice[] = [
  { label: 'Wave', action: 'emote_wave' },
  { label: 'Salute', action: 'emote_salute' },
  { label: 'Point', action: 'emote_point' },
  { label: 'Come', action: 'emote_come' },
  { label: 'Agree', action: 'emote_agree' },
  { label: 'Disagree', action: 'emote_disagree' },
  { label: 'Wait', action: 'emote_wait' },
  { label: 'Cheer', action: 'emote_cheer' },
];

const op = (is: string) => ({ signal: 'control.operator_mode', is });
const SHIP: Choice[] = [
  { label: 'Flight', action: 'v_set_flight_mode', when: op('FLIGHT') },
  { label: 'Guns', action: 'v_set_guns_mode', when: op('GUNS') },
  { label: 'Scan', action: 'v_set_scan_mode', when: op('SCAN') },
  { label: 'Quantum', action: 'v_set_quantum_mode', when: op('QUANTUM') },
  { label: 'Mining', action: 'v_set_mining_mode', when: op('MINING') },
  { label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } },
  { label: 'Gear', action: 'v_toggle_landing_system', when: { signal: 'control.gear', is: 'DOWN' } },
  { label: 'Shields', action: 'v_power_toggle_shields', when: { signal: 'control.power.shields', is: 'ON' } },
];

const emotes = { kind: 'wheel', label: 'Emotes', items: EMOTES } satisfies Omit<WheelEl, 'at'>;
const ship = { kind: 'wheel', label: 'Ship', items: SHIP } satisfies Omit<WheelEl, 'at'>;
const pages = {
  kind: 'wheel_menu',
  label: 'Pages',
  items: [
    { label: 'Pages', go: 'pages' },
    { label: 'All pages', go: 'overview' },
  ],
  drag: true,
} satisfies Omit<WheelMenuEl, 'at'>;
const actions = {
  kind: 'wheel_menu',
  label: 'Actions',
  items: [
    {
      label: 'Ship',
      icon: 'rocket',
      items: [
        { label: 'Lights', action: 'v_lights', when: { signal: 'control.lights', is: 'ON' } },
        { label: 'Gear', action: 'v_toggle_landing_system', when: { signal: 'control.gear', is: 'DOWN' } },
        { label: 'SCM', action: 'v_master_mode_set_scm', when: { signal: 'control.master_mode', is: 'SCM' } },
        { label: 'NAV', action: 'v_master_mode_set_nav', when: { signal: 'control.master_mode', is: 'NAV' } },
        { label: 'Ping', action: 'v_invoke_ping' },
      ],
    },
    { label: 'Modes', icon: 'sliders-horizontal', items: SHIP.slice(0, 5) },
    {
      label: 'On foot',
      icon: 'backpack',
      items: [
        { label: 'mobiGlas', action: 'mobiglas' },
        { label: 'Flashlight', action: 'toggle_flashlight' },
        { label: 'Visor wipe', action: 'visor_wipe' },
      ],
    },
    { label: 'Emotes', icon: 'hand', items: EMOTES },
  ],
  drag: true,
} satisfies Omit<WheelMenuEl, 'at'>;

export default panels({
  id: 'wheels',
  label: 'Wheels',
  order: 95,
  panels: {
    'builtin-emote-wheel': {
      name: 'Emote wheel',
      title: 'Emotes',
      // Six columns at least: at five, two keys across leave "Disagree" under 11 px in a wide face.
      size: { default: [6, 6], min: [6, 6], max: [12, 12] },
      elements: [{ ...emotes, at: [0, 0, 24, 24] }],
    },
    'builtin-ship-wheel': {
      name: 'Ship wheel',
      title: 'Ship',
      needs: pilotSeat,
      size: { default: [6, 6], min: [5, 6], max: [12, 12] },
      elements: [{ ...ship, at: [0, 0, 24, 24] }],
    },
    'builtin-pages-wheel': {
      name: 'Pages wheel',
      size: { default: [6, 6], min: [6, 6], max: [12, 12] },
      elements: [{ ...pages, at: [0, 0, 24, 24] }],
    },
    'builtin-actions-wheel': {
      name: 'Actions wheel',
      size: { default: [6, 6], min: [6, 6], max: [12, 12] },
      elements: [{ ...actions, at: [0, 0, 24, 24] }],
    },
  },
});
