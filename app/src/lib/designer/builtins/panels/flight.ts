/**
 * Built-in panels: flight (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Speed is the
 * value of the group; height, climb, G and boost stand beside it. The climb names its own direction
 * ("Climb" or "Sink", with an arrow) and the height over the ground turns into "Landed" on the pad. Read-only
 * data; one author at a time owns this file.
 */
import type { BarEl, CompassEl, Element, GaugeEl, LampsEl, ReadoutEl, Rect, StackEl, TapeEl, TextSize } from '../../panel.ts';
import { inShip, panels } from '../_panels.ts';

// The limits of the alert rules (alerts.default.json), so a colour and an alert agree: boost low at
// 25 % and empty at 1 %, G-load at 9, gear down over 120 m/s.
const speed = { kind: 'readout', signal: 'ship.speed', label: 'Speed', format: 'int', unit: 'm/s' } satisfies Omit<ReadoutEl, 'at'>;
// 30 degree marks, six at most: each keeps its number while the scale moves.
const headingTape = { kind: 'tape', signal: 'ship.heading', step: 30, span: 160 } satisfies Omit<TapeEl, 'at'>;
const ring = { kind: 'compass', signal: 'ship.heading' } satisfies Omit<CompassEl, 'at'>;
const altitude = { kind: 'readout', signal: 'ship.altitude', label: 'Altitude', format: 'distance' } satisfies Omit<ReadoutEl, 'at'>;
const air = { kind: 'readout', signal: 'ship.atmosphere', label: 'Air', format: 'text' } satisfies Omit<ReadoutEl, 'at'>;
const g = { kind: 'readout', signal: 'ship.g', label: 'G now', format: '1dp', unit: 'G', tones: [{ above: 8.95, tone: 'danger' }, { above: 6, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const peak = { kind: 'readout', signal: 'ship.g_peak', label: 'Peak', format: '1dp', unit: 'G' } satisfies Omit<ReadoutEl, 'at'>;
const SPENT: GaugeEl['tones'] = [{ below: 0.015, tone: 'danger' }, { below: 0.255, tone: 'warn' }];
const boost = { kind: 'gauge', signal: 'ship.boost', label: 'Boost', sweep: 270, tones: SPENT } satisfies Omit<GaugeEl, 'at'>;
const boostBar = { kind: 'bar', signal: 'ship.boost', label: 'Boost', tones: SPENT } satisfies Omit<BarEl, 'at'>;

/** Vertical speed under a name that says which way; the sinking one cautions from `limit` m/s. */
function climb(at: Rect, size: TextSize, limit = 50): StackEl {
  const el = { kind: 'readout', signal: 'ship.vertical_speed', format: 'int', unit: 'm/s', at, size } satisfies ReadoutEl;
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'ship.vertical_speed', above: 0.5 }, elements: [{ ...el, label: 'Climb', icon: 'arrow-up' }] },
      { when: { signal: 'ship.vertical_speed', below: -0.5 }, elements: [{ ...el, label: 'Sink', icon: 'arrow-down', tones: [{ below: -limit, tone: 'warn' }] }] },
    ],
    else: [{ ...el, label: 'Climb' }],
  };
}

/** Height over the ground by radar; "Landed" once down. `near`: caution under 50 m (not while landing, where low is the aim). */
function ground(at: Rect, size: TextSize, near = true): StackEl {
  const el = { kind: 'readout', signal: 'ship.altitude_radar', format: 'distance', label: 'To ground', at, size } satisfies ReadoutEl;
  return {
    kind: 'stack',
    at,
    cases: [{ when: { signal: 'ship.landed', is: true }, elements: [{ kind: 'readout', signal: 'ship.landed', label: 'To ground', map: { true: 'Landed' }, tones: [{ is: true, tone: 'ok' }], at, size }] }],
    else: [near ? { ...el, tones: [{ below: 50, tone: 'warn' }] } : el],
  };
}

/** The boost in a word: out, in use, low until it has recovered, or idle (short words: a narrow tile keeps their name). */
function burn(at: Rect, size: TextSize): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'ship.boost', below: 0.015 }, elements: [{ kind: 'readout', signal: 'ship.boost.critical', label: 'State', map: { true: 'Out', false: 'Out' }, tones: [{ is: true, tone: 'danger' }, { is: false, tone: 'danger' }], at, size }] },
      { when: { signal: 'ship.boost.engaged', is: true }, elements: [{ kind: 'readout', signal: 'ship.boost.engaged', label: 'State', icon: 'zap', map: { true: 'In use' }, at, size }] },
      { when: { any: [{ signal: 'ship.boost.critical', is: true }, { signal: 'ship.boost', below: 0.255 }] }, elements: [{ kind: 'readout', signal: 'ship.boost.critical', label: 'State', map: { true: 'Low', false: 'Low' }, tones: [{ is: true, tone: 'warn' }, { is: false, tone: 'warn' }], at, size }] },
    ],
    else: [{ kind: 'readout', signal: 'ship.boost.engaged', label: 'State', map: { false: 'Idle' }, at, size }],
  };
}

const GEAR = { UP: 'Up', DEPLOYING: 'Extends', DOWN: 'Down', RETRACTING: 'Retracts' };
/** The gear: green when down, a caution when it is still up under 200 m. */
function gear(at: Rect, size: TextSize): StackEl {
  const el = { kind: 'readout', signal: 'control.gear', label: 'Gear', map: GEAR, at, size } satisfies ReadoutEl;
  return {
    kind: 'stack',
    at,
    cases: [{ when: { signal: 'ship.altitude_radar', below: 200 }, elements: [{ ...el, tones: [{ is: 'DOWN', tone: 'ok' }, { is: 'UP', tone: 'warn' }] }] }],
    else: [{ ...el, tones: [{ is: 'DOWN', tone: 'ok' }] }],
  };
}
/** Speed on the way down: a caution over the gear's own limit once it is out. */
function approach(at: Rect, size: TextSize): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [{ when: { signal: 'control.gear', is: 'DOWN' }, elements: [{ ...speed, tones: [{ above: 120, tone: 'warn' }], at, size }] }],
    else: [{ ...speed, at, size }],
  };
}

/** What would spoil it: something close by, and the gear out at too high a speed. */
const watch = (at: Rect, columns: number): LampsEl => ({
  kind: 'lamps',
  at,
  size: 'l',
  columns,
  items: [
    { signal: 'alert.proximity_warning', label: 'Obstacle', map: { active: 'Close', clear: 'Clear' } },
    { signal: 'alert.gear_overspeed', label: 'Gear speed', map: { active: 'Too fast', clear: 'OK' } },
  ],
});

const ASSISTS: LampsEl['items'] = [
  { signal: 'control.master_mode', label: 'Mode' },
  { signal: 'control.ifcs.decoupled', label: 'Flight', map: { COUPLED: 'Coupled', DECOUPLED: 'Decoupled' } },
  { signal: 'control.ifcs.g_safe', label: 'G-safe', map: { ON: 'On', ARMED: 'Armed', OFF: 'Off' } },
  { signal: 'control.ifcs.esp', label: 'ESP', map: { ON: 'On', ARMED: 'Armed', OFF: 'Off' } },
];
const assists = (columns: number): Element[] => [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns, items: ASSISTS }];

export default panels({
  id: 'flight',
  label: 'Flight',
  order: 20,
  panels: {
    'builtin-speed': {
      name: 'Speed',
      title: 'Speed',
      size: { default: [6, 4], min: [5, 3], max: [12, 6] },
      needs: inShip,
      elements: [
        { ...speed, label: 'Now', size: 'xl', at: [0, 0, 24, 15] },
        { ...boostBar, at: [0, 15, 24, 9] },
      ],
    },
    'builtin-heading': {
      name: 'Heading',
      title: 'Heading',
      size: { default: [6, 5], min: [4, 4], max: [12, 12] },
      needs: inShip,
      elements: [{ ...ring, size: 'l', at: [0, 0, 24, 24] }],
      shapes: {
        strip: {
          elements: [{ ...headingTape, size: 'xl', at: [0, 1, 24, 22] }],
        },
      },
    },
    'builtin-altitude': {
      name: 'Altitude',
      title: 'Height',
      size: { default: [8, 5], min: [6, 4], max: [14, 8] },
      needs: inShip,
      elements: [
        { ...altitude, size: 'xl', at: [0, 0, 24, 13] },
        climb([0, 14, 8, 10], 'm'),
        ground([8, 14, 9, 10], 'm'),
        { ...air, at: [17, 14, 7, 10] },
      ],
      shapes: {
        strip: {
          elements: [{ ...altitude, size: 'xl', at: [0, 0, 9, 24] }, climb([9, 0, 5, 24], 'l'), ground([14, 0, 5, 24], 'l'), { ...air, at: [19, 0, 5, 24] }],
        },
        tall: {
          elements: [{ ...altitude, size: 'xl', at: [0, 0, 24, 8] }, climb([0, 8, 24, 6], 'l'), ground([0, 14, 24, 5], 'l'), { ...air, at: [0, 19, 24, 5] }],
        },
        column: {
          elements: [{ ...altitude, size: 'xl', at: [0, 0, 24, 6] }, climb([0, 6, 24, 6], 'l'), ground([0, 12, 24, 6], 'l'), { ...air, at: [0, 18, 24, 6] }],
        },
      },
    },
    'builtin-g': {
      name: 'G-force',
      title: 'G-force',
      size: { default: [5, 4], min: [4, 3], max: [10, 6] },
      needs: inShip,
      elements: [
        { ...g, label: 'Now', size: 'xl', at: [0, 0, 24, 15] },
        { ...peak, at: [0, 15, 24, 9] },
      ],
      shapes: {
        wide: {
          elements: [
            { ...g, label: 'Now', size: 'xl', at: [0, 0, 15, 24] },
            { ...peak, size: 'l', at: [15, 0, 9, 24] },
          ],
        },
        strip: {
          elements: [
            { ...g, label: 'Now', size: 'xl', at: [0, 0, 13, 24] },
            { ...peak, size: 'l', at: [13, 0, 11, 24] },
          ],
        },
      },
    },
    'builtin-boost': {
      name: 'Boost',
      title: 'Boost',
      size: { default: [6, 4], min: [5, 3], max: [12, 8] },
      needs: inShip,
      elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 14, 24] }, burn([15, 3, 9, 18], 'l')],
      shapes: {
        tall: { elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 24, 16] }, burn([0, 17, 24, 7], 'l')] },
        column: { elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 24, 14] }, burn([0, 15, 24, 7], 'l')] },
      },
    },
    'builtin-assists': {
      name: 'Flight assists',
      title: 'Assists',
      size: { default: [8, 4], min: [6, 3], max: [16, 6] },
      needs: inShip,
      elements: assists(2),
      shapes: { column: { elements: assists(1) } },
    },
    'builtin-flight-large': {
      name: 'Flight, large',
      title: 'Flight',
      size: { default: [16, 8], min: [12, 6], max: [24, 12] },
      needs: inShip,
      // The same order in every shape: a tile that changes shape keeps each element's own drawing.
      elements: [
        { ...headingTape, size: 'xl', at: [0, 0, 24, 5] },
        { ...speed, size: 'xl', at: [0, 6, 10, 11] },
        { ...altitude, size: 'l', at: [10, 6, 8, 11] },
        { ...boost, size: 'l', at: [18, 6, 6, 11] },
        { ...g, size: 'l', at: [0, 17, 5, 7] },
        { ...peak, size: 'l', at: [5, 17, 5, 7] },
        ground([10, 17, 8, 7], 'l'),
        climb([18, 17, 6, 7], 'l'),
      ],
      shapes: {
        strip: {
          elements: [
            { ...headingTape, size: 'xl', at: [8, 0, 11, 12] },
            { ...speed, size: 'xl', at: [0, 0, 7, 13] },
            { ...altitude, size: 'l', at: [6, 13, 5, 11] },
            { ...boost, size: 'l', at: [20, 0, 4, 24] },
            { ...g, size: 'l', at: [0, 13, 3, 11] },
            { ...peak, size: 'l', at: [3, 13, 3, 11] },
            ground([11, 13, 5, 11], 'l'),
            climb([16, 13, 4, 11], 'l'),
          ],
        },
        tall: {
          elements: [
            { ...headingTape, size: 'xl', at: [0, 0, 24, 3] },
            { ...speed, size: 'xl', at: [0, 4, 13, 8] },
            { ...altitude, size: 'l', at: [0, 12, 24, 4] },
            { ...boost, size: 'l', at: [13, 4, 11, 8] },
            { ...g, size: 'l', at: [0, 20, 12, 4] },
            { ...peak, size: 'l', at: [12, 20, 12, 4] },
            ground([0, 16, 12, 4], 'l'),
            climb([12, 16, 12, 4], 'l'),
          ],
        },
        column: {
          elements: [
            { ...headingTape, size: 'xl', at: [0, 0, 24, 2] },
            { ...speed, size: 'xl', at: [0, 3, 24, 4] },
            { ...altitude, size: 'l', at: [0, 12, 24, 3] },
            { ...boost, size: 'l', at: [0, 7, 24, 5] },
            { ...g, size: 'l', at: [0, 21, 12, 3] },
            { ...peak, size: 'l', at: [12, 21, 12, 3] },
            ground([0, 15, 24, 3], 'l'),
            climb([0, 18, 24, 3], 'l'),
          ],
        },
      },
    },
    'builtin-landing': {
      name: 'Landing',
      title: 'Landing',
      size: { default: [14, 6], min: [9, 5], max: [24, 12] },
      needs: inShip,
      elements: [ground([0, 0, 13, 13], 'xl', false), climb([13, 0, 11, 13], 'l', 10), gear([0, 13, 8, 11], 'l'), approach([8, 13, 8, 11], 'l'), watch([16, 13, 8, 11], 1)],
      shapes: {
        strip: { elements: [ground([0, 0, 6, 24], 'xl', false), climb([6, 0, 4, 24], 'l', 10), gear([10, 0, 5, 24], 'l'), approach([15, 0, 4, 24], 'l'), watch([19, 0, 5, 24], 1)] },
        tall: { elements: [ground([0, 0, 24, 8], 'xl', false), climb([0, 8, 24, 6], 'l', 10), gear([0, 14, 12, 5], 'l'), approach([12, 14, 12, 5], 'l'), watch([0, 19, 24, 5], 2)] },
        column: { elements: [ground([0, 0, 24, 6], 'xl', false), climb([0, 6, 24, 5], 'l', 10), gear([0, 11, 24, 4], 'l'), approach([0, 15, 24, 4], 'l'), watch([0, 19, 24, 5], 1)] },
      },
    },
  },
});
