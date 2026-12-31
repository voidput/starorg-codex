/**
 * Built-in panels: flight (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Speed is the
 * value of the group; height, climb, G and boost stand beside it. Vertical speed
 * is one signed number everywhere, and the height over the ground turns into "Landed" on the pad. Read-only
 * data; one author at a time owns this file.
 */
import type { BarEl, CompassEl, DialEl, Element, GaugeEl, LampEl, LampsEl, ReadoutEl, Rect, StackEl, TapeEl, TextSize } from '../../panel.ts';
import { panels, pilotSeat } from '../_panels.ts';

// The limits of the alert rules (alerts.default.json), so a colour and an alert agree: boost low at
// 25 % and empty at 1 %, G-load at 9, gear down over 120 m/s.
const speed = { kind: 'readout', signal: 'ship.speed', label: 'Speed', format: 'int', unit: 'm/s' } satisfies Omit<ReadoutEl, 'at'>;
// 30 degree marks, six at most: each keeps its number while the scale moves.
const headingTape = { kind: 'tape', signal: 'ship.heading', step: 30, span: 160 } satisfies Omit<TapeEl, 'at'>;
/** The walls at the sides of the view, as a head-up display has them: a tall scale sliding past the value. */
const speedWall = { kind: 'tape', signal: 'ship.speed', step: 10, span: 120 } satisfies Omit<TapeEl, 'at'>;
const heightWall = { kind: 'tape', signal: 'ship.altitude', step: 50, span: 600 } satisfies Omit<TapeEl, 'at'>;
const ring = { kind: 'compass', signal: 'ship.heading' } satisfies Omit<CompassEl, 'at'>;
const altitude = { kind: 'readout', signal: 'ship.altitude', label: 'Altitude', format: 'distance' } satisfies Omit<ReadoutEl, 'at'>;
const air = { kind: 'readout', signal: 'ship.atmosphere', label: 'Air', format: 'text' } satisfies Omit<ReadoutEl, 'at'>;
const g = { kind: 'readout', signal: 'ship.g', label: 'G now', format: '1dp', unit: 'G', tones: [{ above: 8.95, tone: 'danger' }, { above: 6, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
/** The whole scale of a ship: slow flight low on the left, NAV speeds to the right. */
const speedDial = { kind: 'dial', signal: 'ship.speed', label: 'Speed', format: 'int', min: 0, max: 1200 } satisfies Omit<DialEl, 'at'>;
/** G now by the needle, the peak as the mark on the rim. */
const gDial = { kind: 'dial', signal: 'ship.g', label: 'G now', format: '1dp', min: -2, max: 12, peak: 'ship.g_peak', tones: [{ above: 8.95, tone: 'danger' }, { above: 6, tone: 'warn' }] } satisfies Omit<DialEl, 'at'>;
const peak = { kind: 'readout', signal: 'ship.g_peak', label: 'Peak', format: '1dp', unit: 'G' } satisfies Omit<ReadoutEl, 'at'>;
const SPENT: GaugeEl['tones'] = [{ below: 0.015, tone: 'danger' }, { below: 0.255, tone: 'warn' }];
const boost = { kind: 'gauge', signal: 'ship.boost', label: 'Boost', sweep: 270, tones: SPENT } satisfies Omit<GaugeEl, 'at'>;
const boostBar = { kind: 'bar', signal: 'ship.boost', label: 'Boost', tones: SPENT } satisfies Omit<BarEl, 'at'>;

/** Vertical speed as one signed number; a caution from `limit` m/s down, red when that is close to the ground. */
function climb(at: Rect, size: TextSize, limit = 50): StackEl {
  const el = { kind: 'readout', signal: 'ship.vertical_speed', label: 'Vertical speed', format: 'int', unit: 'm/s', at, size } satisfies ReadoutEl;
  return {
    kind: 'stack',
    at,
    cases: [{ when: { all: [{ signal: 'ship.altitude_radar', below: 100 }, { signal: 'ship.vertical_speed', below: -10 }] }, elements: [{ ...el, tones: [{ below: -10, tone: 'danger' }] }] }],
    else: [{ ...el, tones: [{ below: -limit, tone: 'warn' }] }],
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
/** The gear: green when down, a caution when it is still up under 200 m. A tap on it moves the gear, as the Gear key does. */
function gear(at: Rect, size: TextSize): StackEl {
  const el = { kind: 'readout', signal: 'control.gear', label: 'Gear', map: GEAR, at, size, press: { tap: 'v_toggle_landing_system' } } satisfies ReadoutEl;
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
    cases: [{ when: { signal: 'control.gear', is: 'DOWN' }, elements: [{ ...speed, tones: [{ above: 120, tone: 'danger' }], at, size }] }],
    else: [{ ...speed, at, size }],
  };
}

/** Something close by. */
const near = (at: Rect): LampEl => ({ kind: 'lamp', at, size: 'l', signal: 'alert.proximity_warning', label: 'Around you', map: { active: 'Too close', clear: 'Clear' } });

const ASSISTS: LampsEl['items'] = [
  { signal: 'control.master_mode', label: 'Mode' },
  { signal: 'control.ifcs.decoupled', label: 'Coupling', map: { COUPLED: 'Coupled', DECOUPLED: 'Decoupled' } },
  { signal: 'control.ifcs.g_safe', label: 'G-safe', map: { ON: 'On', ARMED: 'Armed', OFF: 'Off' } },
  { signal: 'control.ifcs.esp', label: 'ESP', map: { ON: 'On', ARMED: 'Armed', OFF: 'Off' } },
];
/** The three that change how she flies, as one row of the flight panel (the mode has its own keys). */
const assistRow = (at: Rect): LampsEl => ({ kind: 'lamps', at, columns: 3, items: ASSISTS.slice(1) });
const assists = (columns: number): Element[] => [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns, items: ASSISTS }];

type Body = Readonly<Record<'main' | 'strip' | 'desk' | 'tall' | 'column', Element[]>>;
/** Speed left, load and boost right, where you are between them. The same order in every shape. */
const FLIGHT: Body = {
  main: [
    { ...headingTape, size: 'xl', at: [0, 0, 24, 4] },
    { ...speedDial, at: [0, 4, 8, 14] },
    { ...altitude, size: 'l', at: [8, 4, 9, 5] },
    ground([8, 9, 9, 5], 'l'),
    climb([8, 14, 9, 5], 'l'),
    { ...gDial, at: [17, 4, 7, 10] },
    { ...peak, at: [17, 14, 7, 5] },
    assistRow([0, 19, 17, 5]),
    { ...boostBar, size: 'l', at: [17, 19, 7, 5] },
  ],
  strip: [
    { ...headingTape, size: 'xl', at: [7, 0, 11, 6] },
    { ...speedDial, at: [0, 0, 7, 24] },
    { ...altitude, size: 'xl', at: [7, 6, 6, 7] },
    ground([7, 13, 6, 6], 'l'),
    climb([13, 6, 5, 7], 'l'),
    { ...boost, size: 'l', at: [18, 0, 6, 15] },
    { ...g, size: 'l', at: [13, 13, 5, 6] },
    { ...peak, size: 'l', at: [19, 15, 5, 4] },
    assistRow([7, 19, 17, 5]),
  ],
  desk: [
    { ...headingTape, size: 'xl', at: [0, 0, 24, 4] },
    { ...speedDial, at: [0, 4, 14, 12] },
    { ...altitude, size: 'l', at: [14, 4, 10, 4] },
    ground([14, 8, 10, 4], 'l'),
    climb([14, 12, 10, 4], 'l'),
    { ...boostBar, at: [0, 16, 13, 4] },
    { ...g, at: [14, 16, 5, 4] },
    { ...peak, at: [19, 16, 5, 4] },
    assistRow([0, 20, 24, 4]),
  ],
  tall: [
    { ...headingTape, size: 'xl', at: [0, 0, 24, 3] },
    { ...speedDial, at: [0, 3, 24, 8] },
    { ...altitude, size: 'l', at: [0, 11, 13, 4] },
    ground([0, 15, 13, 3], 'l'),
    climb([13, 11, 11, 4], 'l'),
    { ...g, size: 'l', at: [13, 15, 6, 3] },
    { ...peak, size: 'l', at: [19, 15, 5, 3] },
    { ...boostBar, size: 'l', at: [0, 18, 24, 3] },
    assistRow([0, 21, 24, 3]),
  ],
  column: [
    { ...headingTape, size: 'xl', at: [0, 0, 24, 2] },
    { ...speedDial, at: [0, 3, 24, 7] },
    { ...altitude, size: 'l', at: [0, 10, 24, 3] },
    ground([0, 13, 24, 3], 'l'),
    climb([0, 16, 24, 3], 'l'),
    { ...g, size: 'l', at: [0, 19, 13, 3] },
    { ...peak, size: 'l', at: [13, 19, 11, 3] },
    { ...boostBar, at: [0, 22, 24, 2] },
  ],
};
/** In this order on every shape: to ground, vertical speed, gear, speed, around you. */
const LANDING: Body = {
  main: [ground([0, 0, 13, 13], 'xl', false), climb([13, 0, 11, 13], 'xl', 10), gear([0, 13, 9, 11], 'xl'), approach([9, 13, 7, 11], 'l'), near([16, 14, 8, 9])],
  strip: [ground([0, 0, 6, 24], 'xl', false), climb([6, 0, 5, 24], 'xl', 10), gear([11, 0, 5, 24], 'xl'), approach([16, 0, 4, 24], 'l'), near([20, 4, 4, 16])],
  desk: [ground([0, 0, 13, 13], 'xl', false), climb([13, 0, 11, 13], 'xl', 10), gear([0, 13, 9, 11], 'xl'), approach([9, 13, 7, 11], 'l'), near([16, 14, 8, 9])],
  tall: [ground([0, 0, 24, 7], 'xl', false), climb([0, 7, 24, 6], 'xl', 10), gear([0, 13, 13, 6], 'xl'), approach([13, 13, 11, 6], 'l'), near([0, 19, 24, 5])],
  column: [ground([0, 0, 24, 6], 'xl', false), climb([0, 6, 24, 5], 'xl', 10), gear([0, 11, 24, 5], 'xl'), approach([0, 16, 24, 4], 'l'), near([0, 20, 24, 4])],
};
const shapesOf = (b: Body) => ({ strip: { elements: b.strip }, desk: { elements: b.desk }, tall: { elements: b.tall }, column: { elements: b.column } });
/** The flight figures; while the gear is on its way or down, the landing's in their place. */
const live = (k: keyof Body): Element[] => [
  { kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: { any: [{ signal: 'control.gear', is: 'DOWN' }, { signal: 'control.gear', is: 'DEPLOYING' }] }, elements: LANDING[k] }], else: FLIGHT[k] },
];

export default panels({
  id: 'flight',
  label: 'Flight',
  order: 20,
  panels: {
    'builtin-speed': {
      name: 'Speed',
      title: 'Speed',
      size: { default: [6, 4], min: [5, 3], max: [12, 6] },
      needs: pilotSeat,
      elements: [
        { ...speed, label: 'Now', size: 'xl', at: [0, 0, 24, 15] },
        { ...boostBar, at: [0, 15, 24, 9] },
      ],
    },
    'builtin-heading': {
      name: 'Heading',
      title: 'Heading',
      size: { default: [6, 5], min: [4, 4], max: [12, 12] },
      needs: pilotSeat,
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
      size: { default: [8, 5], min: [7, 4], max: [14, 8] },
      needs: pilotSeat,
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
      size: { default: [5, 4], min: [5, 4], max: [10, 6] },
      needs: pilotSeat,
      elements: [
        { ...gDial, at: [0, 0, 24, 18] },
        { ...peak, at: [0, 18, 24, 6] },
      ],
      shapes: {
        wide: { elements: [{ ...gDial, at: [0, 0, 15, 24] }, { ...peak, size: 'l', at: [15, 4, 9, 16] }] },
        strip: { elements: [{ ...gDial, at: [0, 0, 13, 24] }, { ...peak, size: 'l', at: [13, 0, 11, 24] }] },
      },
    },
    'builtin-boost': {
      name: 'Boost',
      title: 'Boost',
      size: { default: [6, 4], min: [6, 3], max: [12, 8] },
      needs: pilotSeat,
      elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 14, 24] }, burn([15, 3, 9, 18], 'l')],
      shapes: {
        tall: { elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 24, 16] }, burn([0, 17, 24, 7], 'l')] },
        column: { elements: [{ ...boost, label: 'Left', size: 'l', at: [0, 0, 24, 14] }, burn([0, 15, 24, 7], 'l')] },
      },
    },
    'builtin-assists': {
      name: 'Flight assists',
      title: 'Assists',
      size: { default: [8, 4], min: [7, 3], max: [16, 6] },
      needs: pilotSeat,
      elements: assists(2),
      shapes: { column: { elements: assists(1) } },
    },
    'builtin-flight-large': {
      name: 'Flight, large',
      title: 'Flight',
      size: { default: [15, 7], min: [14, 7], max: [24, 12] },
      needs: pilotSeat,
      elements: FLIGHT.main,
      shapes: shapesOf(FLIGHT),
    },
    'builtin-flight-live': {
      name: 'Flight that turns to landing',
      title: 'Flight',
      size: { default: [15, 7], min: [14, 7], max: [24, 12] },
      needs: pilotSeat,
      elements: live('main'),
      shapes: { strip: { elements: live('strip') }, desk: { elements: live('desk') }, tall: { elements: live('tall') }, column: { elements: live('column') } },
    },
    'builtin-speed-wall': {
      name: 'Speed wall',
      title: 'Speed',
      size: { default: [4, 9], min: [3, 5], max: [6, 12] },
      needs: pilotSeat,
      // Short of the whole width by one: a wall for the left of the view, its scale on the outer edge.
      elements: [{ ...speedWall, size: 'l', at: [0, 0, 23, 24] }],
    },
    'builtin-altitude-wall': {
      name: 'Altitude wall',
      title: 'Altitude',
      size: { default: [4, 9], min: [3, 5], max: [6, 12] },
      needs: pilotSeat,
      elements: [{ ...heightWall, size: 'l', at: [0, 0, 24, 24] }],
    },
    'builtin-speed-altitude-walls': {
      name: 'Speed and altitude walls',
      title: 'Speed and altitude',
      size: { default: [12, 8], min: [9, 5], max: [24, 12] },
      needs: pilotSeat,
      elements: [
        { ...speedWall, size: 'l', at: [0, 0, 7, 24] },
        { ...ring, at: [8, 0, 8, 15] },
        climb([8, 16, 8, 8], 'm'),
        { ...heightWall, size: 'l', at: [17, 0, 7, 24] },
      ],
    },
    'builtin-landing': {
      name: 'Landing',
      title: 'Landing',
      size: { default: [14, 6], min: [11, 5], max: [24, 12] },
      needs: pilotSeat,
      elements: LANDING.main,
      shapes: shapesOf(LANDING),
    },
  },
});
