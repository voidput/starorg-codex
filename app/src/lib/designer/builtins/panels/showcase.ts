/**
 * Built-in panels: the instruments and controls of step U7, one panel each that shows what it is for
 * (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time
 * owns this file.
 */
import type { Choice, Element, Enabled, LevelsEl, ProgressEl, StackEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { JUMP_STEPS, MISSILE_LAMP, inShip, panels, pilotSeat } from '../_panels.ts';

const inSeat: Enabled = { when: { signal: 'game.in_ship', is: true }, reason: 'Only in a ship' };
/**
 * The limits of Reserves, large (systems.ts), which are the alert rules': "at or below" there, a
 * tone's "below" one step of 0.01 above. Quantum at exactly 0 is a ship without a drive (muted); hydrogen
 * at 0 with the main power off is engines off (muted, as the alert keeps quiet).
 */
const reserves = [
  { signal: 'ship.hull', label: 'Hull', tones: [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }] },
  { signal: 'ship.shield', label: 'Shields', tones: [{ below: 0.01, tone: 'danger' }, { below: 0.26, tone: 'warn' }] },
  { signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: [{ below: 0.11, tone: 'danger' }, { below: 0.21, tone: 'warn' }] },
  { signal: 'ship.fuel.quantum', label: 'Quantum', tones: [{ is: 0, tone: 'dim' }, { below: 0.21, tone: 'warn' }] },
] satisfies LevelsEl['items'];
/**
 * The share of a jump done. The game sends it only in a jump with a distance (and the app forgets it
 * the frame the jump ends), so outside one the drive's state says why there is none, and for half a
 * minute after a jump that you are there (Game.log).
 */
const jumpProgress = (style?: ProgressEl['style']): StackEl => {
  const at: [number, number, number, number] = [0, 0, 24, 24];
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'ship.quantum.progress', above: -1 }, elements: [{ kind: 'progress', at, signal: 'ship.quantum.progress', time: 'ship.quantum.eta', label: 'Jump done', done_text: 'Arrived', ...(style ? { style } : {}) }] },
      { when: { signal: 'ship.quantum.state', is: 'traveling' }, elements: [{ kind: 'readout', at: [0, 0, 24, 15], size: 'l', signal: 'ship.quantum.state', label: 'Jump', map: { traveling: 'In travel' } }, { kind: 'text', at: [0, 16, 24, 8], role: 'note', text: 'No progress from the game' }] },
      { when: { all: [{ signal: 'game.log.quantum_arrived.since', below: 30 }, { signal: 'ship.quantum.state', not: 'traveling' }] }, elements: [{ kind: 'text', at, size: 'xl', role: 'title', text: 'Arrived' }] },
    ],
    else: [{ kind: 'readout', at, size: 'l', signal: 'ship.quantum.state', label: 'Jump', map: { off: 'Drive off', idle: 'Not in a jump', aligning: 'Aligning', cooldown: 'Cooling down' }, tones: ['off', 'idle', 'cooldown'].map((is) => ({ is, tone: 'dim' as const })) }],
  };
};
const PARKED: Rule = { all: [{ signal: 'control.power.main', is: 'OFF' }, { signal: 'ship.fuel.hydrogen', below: 0.01 }] };
/** The reserves as `style`; parked, hydrogen at 0 is muted. */
const reserveLevels = (style: LevelsEl['style'], more: LevelsEl['items'] = []): StackEl => {
  const at: [number, number, number, number] = [0, 0, 24, 24];
  const parked = reserves.map((r) => (r.signal === 'ship.fuel.hydrogen' ? { ...r, tones: [{ is: 0, tone: 'dim' as const }] } : r));
  return { kind: 'stack', at, cases: [{ when: PARKED, elements: [{ kind: 'levels', at, items: [...parked, ...more], style }] }], else: [{ kind: 'levels', at, items: [...reserves, ...more], style }] };
};

/** The same keys under each other, for a tall tile and a column. */
const under = (keys: readonly Element[], heights: readonly number[]) => {
  let y = 0;
  const elements = keys.map((k, i) => {
    const at: [number, number, number, number] = [0, y, 24, heights[i]!];
    y += heights[i]!;
    return { ...k, at } as Element;
  });
  return { tall: { elements }, column: { elements } };
};

const mode = (label: string, key: string, action: string, icon: Choice['icon']): Choice => ({ label, action, when: { signal: 'control.operator_mode', is: key }, icon });

const gearKeys: Element[] = [
  {
    kind: 'button',
    at: [0, 0, 8, 24],
    action: 'v_toggle_landing_system',
    label: 'Gear',
    icon: 'plane-landing',
    states: [
      { when: { any: [{ signal: 'control.gear', is: 'DEPLOYING' }, { signal: 'control.gear', is: 'RETRACTING' }] }, label: 'MOVING', look: 'moving' },
      { when: { signal: 'control.gear', is: 'DOWN' }, label: 'DOWN', look: 'on', action: 'v_retract_landing_system' },
      { when: { signal: 'control.gear', is: 'UP' }, label: 'UP', action: 'v_deploy_landing_system' },
    ],
    enabled: inSeat,
  },
  { kind: 'toggle', at: [8, 0, 8, 24], when: { signal: 'control.lights', is: 'ON' }, on: 'v_lights_on', off: 'v_lights_off', label: 'Lights', enabled: inSeat },
  // The game does not report doors reliably (control.doors is unverified, as on Doors): the key toggles and shows no state.
  { kind: 'button', at: [16, 0, 8, 24], action: 'v_toggle_all_doors', label: 'Doors', icon: 'door-open', enabled: inSeat },
];

const powerKeys: Element[] = [
  { kind: 'toggle', at: [0, 0, 12, 24], when: { signal: 'control.power.shields', is: 'ON' }, on: 'v_power_set_shields_on', off: 'v_power_set_shields_off', label: 'Shields', enabled: inSeat },
  { kind: 'toggle', at: [12, 0, 12, 24], when: { signal: 'control.power.weapons', is: 'ON' }, on: 'v_power_set_weapons_on', off: 'v_power_set_weapons_off', label: 'Weapons', enabled: inSeat },
];

const scanKeys: Element[] = [
  { kind: 'button', at: [0, 0, 6, 24], action: 'v_scanning_trigger_scan', label: 'Scan', icon: 'scan-search', enabled: { when: { signal: 'control.operator_mode', is: 'SCAN' }, reason: 'Scan mode first' } },
  { kind: 'button', at: [6, 0, 6, 24], action: 'v_invoke_ping', label: 'Ping', icon: 'radio', enabled: inSeat },
  { kind: 'stepper', at: [12, 0, 12, 24], minus: 'v_dec_scan_focus_level', plus: 'v_inc_scan_focus_level', label: 'Focus', enabled: { when: { signal: 'control.operator_mode', is: 'SCAN' }, reason: 'Scan mode first' } },
];

const pageKeys: Element[] = [
  { kind: 'page', at: [0, 0, 8, 24], go: 'previous' },
  { kind: 'page', at: [8, 0, 8, 24], go: 'follow' },
  { kind: 'page', at: [16, 0, 8, 24], go: 'next' },
];

export default panels({
  id: 'showcase',
  label: 'New instruments',
  order: 120,
  panels: {
    'builtin-reserve-rings': {
      name: 'Reserve rings',
      title: 'Reserves',
      size: { default: [7, 6], min: [7, 4], max: [14, 12] },
      needs: inShip,
      elements: [reserveLevels('nested')],
    },
    'builtin-reserve-bars': {
      name: 'Reserve bars',
      title: 'Reserves',
      size: { default: [8, 5], min: [8, 4], max: [16, 10] },
      needs: inShip,
      elements: [reserveLevels('columns', [{ signal: 'ship.boost', label: 'Boost', tones: [{ below: 0.26, tone: 'warn' }] }])],
    },
    'builtin-speed-dial': {
      name: 'Speed dial',
      title: 'Speed',
      size: { default: [6, 6], min: [6, 4], max: [12, 12] },
      needs: pilotSeat,
      elements: [{ kind: 'dial', at: [0, 0, 24, 24], signal: 'ship.speed', label: 'Speed', format: 'int', min: 0, max: 1200, marks: [{ at: 220 }] }],
    },
    'builtin-g-dial': {
      name: 'G dial',
      title: 'G load',
      size: { default: [6, 6], min: [6, 4], max: [12, 12] },
      needs: pilotSeat,
      elements: [{ kind: 'dial', at: [0, 0, 24, 24], signal: 'ship.g', label: 'Now', format: '1dp', min: -2, max: 12, peak: 'ship.g_peak', tones: [{ above: 8.95, tone: 'danger' }, { above: 6, tone: 'warn' }] }],
    },
    'builtin-jump-steps': {
      name: 'Jump phases',
      title: 'Quantum drive',
      size: { default: [12, 3], min: [10, 2], max: [24, 6] },
      needs: inShip,
      elements: [{ kind: 'steps', at: [0, 0, 24, 24], steps: JUMP_STEPS, trail: true }],
    },
    'builtin-jump-progress': {
      name: 'Jump progress',
      title: 'Jump',
      size: { default: [6, 6], min: [6, 3], max: [14, 12] },
      needs: inShip,
      elements: [jumpProgress()],
      shapes: { strip: { elements: [jumpProgress('bar')] } },
    },
    'builtin-objectives': {
      name: 'Objectives done',
      title: 'Contract',
      size: { default: [8, 3], min: [7, 2], max: [16, 6] },
      elements: [{ kind: 'progress', at: [0, 0, 24, 24], signal: 'mission.tracked.objectives_done', goal_signal: 'mission.tracked.objectives_total', time: 'mission.tracked.ends_at', label: 'Objectives', done_text: 'All done', style: 'bar' }],
    },
    'builtin-shield-chart': {
      name: 'Hull and shields over time',
      title: 'Last five minutes',
      size: { default: [12, 5], min: [10, 4], max: [24, 10] },
      needs: inShip,
      elements: [{ kind: 'chart', at: [0, 0, 24, 24], items: [{ signal: 'ship.shield', label: 'Shields' }, { signal: 'ship.hull', label: 'Hull' }], area: true, window_s: 300, limits: [{ at: 0.3, tone: 'danger' }] }],
    },
    'builtin-warning-banner': {
      name: 'Warning banner',
      title: 'Warning',
      size: { default: [12, 3], min: [8, 2], max: [24, 6] },
      elements: [
        {
          kind: 'banner',
          at: [0, 0, 24, 24],
          items: [
            { when: { signal: 'alert.missile_incoming', is: true }, text: 'Missile incoming', note: 'Break and flare', tone: 'danger' },
            { when: { signal: 'alert.hull_critical', is: true }, text: 'Hull critical: break off', tone: 'danger' },
            { when: { any: [MISSILE_LAMP.locked, MISSILE_LAMP.warning] }, text: 'Missile lock: evade', tone: 'warn' },
            { when: { signal: 'alert.shield_face_down', is: true }, text: 'Shield face down: turn away', tone: 'warn' },
            { when: { signal: 'alert.hydrogen_critical', is: true }, text: 'Fuel critical: land or refuel', tone: 'danger' },
            { when: { signal: 'alert.oxygen_low', is: true }, text: 'Oxygen low: get to air', tone: 'danger' },
          ],
          calm: 'All clear',
        },
      ],
    },
    'builtin-clocks': {
      name: 'Clocks',
      title: 'Time',
      size: { default: [10, 2], min: [9, 2], max: [24, 5] },
      elements: [
        { kind: 'clock', at: [0, 0, 8, 24], zone: 'local', label: 'Here' },
        { kind: 'clock', at: [8, 0, 8, 24], zone: 'utc' },
        { kind: 'clock', at: [16, 0, 8, 24], zone: 'session', label: 'Session' },
      ],
      shapes: {
        tall: { elements: [{ kind: 'clock', at: [0, 0, 24, 8], zone: 'local', label: 'Here' }, { kind: 'clock', at: [0, 8, 24, 8], zone: 'utc' }, { kind: 'clock', at: [0, 16, 24, 8], zone: 'session', label: 'Session' }] },
        column: { elements: [{ kind: 'clock', at: [0, 0, 24, 8], zone: 'local', label: 'Here' }, { kind: 'clock', at: [0, 8, 24, 8], zone: 'utc' }, { kind: 'clock', at: [0, 16, 24, 8], zone: 'session', label: 'Session' }] },
      },
    },
    'builtin-ship-status': {
      name: 'Ship status',
      title: 'Ship',
      size: { default: [9, 6], min: [9, 5], max: [18, 12] },
      needs: inShip,
      elements: [
        {
          kind: 'ship',
          at: [0, 0, 24, 24],
          signal: 'ship.shield.faces',
          hull: 'ship.hull',
          marks: [
            { signal: 'ship.lamp.misl', label: 'Missile', icon: 'bomb' },
            { signal: 'ship.lamp.hit', label: 'Hit', icon: 'zap' },
            { signal: 'ship.lamp.prox', label: 'Proximity', icon: 'circle-dot' },
            { signal: 'ship.lamp.cool', label: 'Cooling', icon: 'fan' },
            { signal: 'ship.lamp.pwr', label: 'Power', icon: 'plug' },
          ],
        },
      ],
    },
    'builtin-gear-key': {
      name: 'Gear, lights and doors',
      title: 'Ship keys',
      size: { default: [10, 4], min: [9, 3], max: [24, 8] },
      needs: pilotSeat,
      elements: gearKeys,
      shapes: under(gearKeys, [8, 8, 8]),
    },
    'builtin-power-keys': {
      name: 'Power switches',
      title: 'Power',
      size: { default: [8, 4], min: [8, 3], max: [20, 8] },
      needs: pilotSeat,
      elements: powerKeys,
      shapes: under(powerKeys, [12, 12]),
    },
    'builtin-flight-mode': {
      name: 'Flight mode key',
      title: 'Flight mode',
      size: { default: [6, 4], min: [6, 3], max: [14, 8] },
      needs: pilotSeat,
      elements: [
        {
          kind: 'button',
          at: [0, 0, 24, 24],
          action: 'v_master_mode_cycle',
          label: 'Mode',
          icon: 'swords',
          states: [
            { when: { signal: 'control.master_mode', is: 'SCM' }, label: 'SCM', look: 'on', icon: 'swords', action: 'v_master_mode_set_nav' },
            { when: { signal: 'control.master_mode', is: 'NAV' }, label: 'NAV', look: 'on', icon: 'navigation', action: 'v_master_mode_set_scm' },
          ],
          enabled: inSeat,
        },
      ],
    },
    'builtin-operator-selector': {
      name: 'Operator mode selector',
      title: 'Operator mode',
      size: { default: [12, 5], min: [10, 4], max: [24, 10] },
      needs: pilotSeat,
      elements: [
        {
          kind: 'selector',
          at: [0, 0, 24, 24],
          items: [
            mode('Flight', 'FLIGHT', 'v_set_flight_mode', 'rocket'),
            mode('Guns', 'GUNS', 'v_set_guns_mode', 'crosshair'),
            mode('Scan', 'SCAN', 'v_set_scan_mode', 'radar'),
            mode('Quantum', 'QUANTUM', 'v_set_quantum_mode', 'orbit'),
            mode('Mining', 'MINING', 'v_set_mining_mode', 'pickaxe'),
            mode('Salvage', 'SALVAGE', 'v_set_salvage_mode', 'recycle'),
            mode('Refuel', 'REFUEL', 'v_set_refuel_mode', 'fuel'),
          ],
          enabled: inSeat,
        },
      ],
    },
    'builtin-scan-focus': {
      name: 'Scan and focus',
      title: 'Scanner',
      size: { default: [10, 3], min: [10, 3], max: [24, 6] },
      needs: pilotSeat,
      elements: scanKeys,
      shapes: under(scanKeys, [7, 7, 10]),
    },
    'builtin-page-keys': {
      name: 'Page keys',
      title: 'Pages',
      size: { default: [10, 2], min: [10, 2], max: [24, 4] },
      elements: pageKeys,
      shapes: under(pageKeys, [8, 8, 8]),
    },
  },
});
