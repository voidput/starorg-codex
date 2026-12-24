/**
 * Built-in panels: ship systems (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): what is
 * left (rings and bars), the warning lights, the power switches, what is switched off in words, and
 * the last ten minutes. Read-only data; one author at a time owns this file.
 *
 * Tones start where the alert rules do (alerts.default.json). Those say "at or below" and a tone says
 * "below"; the levels move in steps of 0.01, so a tone's limit is one step above the rule's.
 */
import type { BarEl, ButtonEl, Element, GaugeEl, LampsEl, ReadoutEl, Rect, SparkEl, StackEl, TextSize } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { inShip, panels } from '../_panels.ts';

const HULL: GaugeEl['tones'] = [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }];
const SHIELD: GaugeEl['tones'] = [{ below: 0.26, tone: 'warn' }];
const HYDROGEN: GaugeEl['tones'] = [{ below: 0.11, tone: 'danger' }, { below: 0.21, tone: 'warn' }];
/** Exactly nothing: a ship without a quantum drive reads so for good, so it is muted, not an alarm. */
const QUANTUM: GaugeEl['tones'] = [{ is: 0, tone: 'dim' }, { below: 0.21, tone: 'warn' }];
const BOOST: GaugeEl['tones'] = [{ below: 0.26, tone: 'warn' }];

const hull = { signal: 'ship.hull', label: 'Hull', tones: HULL };
const shield = { signal: 'ship.shield', label: 'Shields', tones: SHIELD };
const hydrogen = { signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: HYDROGEN };
const quantum = { signal: 'ship.fuel.quantum', label: 'Quantum', tones: QUANTUM };
const boost = { signal: 'ship.boost', label: 'Boost', tones: BOOST };
type Level = { signal: string; label: string; tones: GaugeEl['tones'] };

const ring = (l: Level, at: Rect, size: TextSize = 'l'): GaugeEl => ({ kind: 'gauge', ...l, at, size, sweep: 270 });
const bar = (l: Level, at: Rect, size: TextSize = 'l'): BarEl => ({ kind: 'bar', ...l, at, size });
const figure = (l: Level, at: Rect): ReadoutEl => ({ kind: 'readout', ...l, at, size: 'l' });
const figureOf = (l: Level, at: Rect): Element => (l === hydrogen ? tank(figure, at) : l === shield ? shieldFigure(at) : figure(l, at));
const line = (l: Level, at: Rect): SparkEl => ({ kind: 'spark', signal: l.signal, at, window_s: 600 });

const NAV: Rule = { signal: 'control.master_mode', is: 'NAV' };
const SHIELDS_OFF: Rule = { signal: 'control.power.shields', is: 'OFF' };

/** The shields' ring; "Off" in its place while their generators are off (by design in NAV: muted there). */
const shieldRing = (at: Rect): StackEl => {
  // In the middle of the ring's place, about as high as the ring's own words.
  const h = Math.min(8, at[3] - 2);
  const box: Rect = [at[0] + 1, at[1] + Math.floor((at[3] - h) / 2), at[2] - 2, h];
  const off = (tone: 'dim' | 'warn'): ReadoutEl => ({ kind: 'readout', at: box, size: 'l', signal: 'control.power.shields', label: 'Shields', map: { OFF: 'Off', ON: 'On' }, tones: [{ is: 'OFF', tone }], align: 'center' });
  return { kind: 'stack', at, cases: [{ when: { all: [SHIELDS_OFF, NAV] }, elements: [off('dim')] }, { when: SHIELDS_OFF, elements: [off('warn')] }], else: [ring(shield, at)] };
};

/** The shields' figure: no caution while NAV rests them. */
const shieldFigure = (at: Rect): StackEl => ({ kind: 'stack', at, cases: [{ when: { all: [SHIELDS_OFF, NAV] }, elements: [figure({ ...shield, tones: [{ below: 2, tone: 'dim' }] }, at)] }], else: [figure(shield, at)] });

/** Hydrogen reads 0 with the engines off: muted then, as the alert keeps quiet. */
const tank = (draw: (l: Level, at: Rect) => Element, at: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [{ when: { all: [{ signal: 'control.power.main', is: 'OFF' }, { signal: 'ship.fuel.hydrogen', below: 0.01 }] }, elements: [draw({ ...hydrogen, tones: [{ is: 0, tone: 'dim' }] }, at)] }],
  else: [draw(hydrogen, at)],
});

// ---- Warning lights -------------------------------------------------------------------------------

const SYSTEM = { nominal: 'OK', off: 'Off', minor: 'Minor', major: 'Major', unknown: '–' };
const THREAT = { ...SYSTEM, nominal: 'Clear', off: 'Clear' };
const LIGHTS: LampsEl['items'] = [
  ...(['pwr', 'wpn', 'thr', 'shld', 'cool', 'qdrv', 'radr'] as const).map((k) => ({ signal: `ship.lamp.${k}`, label: k.toUpperCase(), map: SYSTEM })),
  ...(['prox', 'hit', 'misl'] as const).map((k) => ({ signal: `ship.lamp.${k}`, label: k.toUpperCase(), map: THREAT })),
];
const lights = (columns: number): LampsEl => ({ kind: 'lamps', at: [0, 0, 24, 24], size: 'xl', columns, items: LIGHTS });

// ---- Power ----------------------------------------------------------------------------------------

type Switch = { signal: string; label: string };
const SHIELDS: Switch = { signal: 'control.power.shields', label: 'Shields' };
const EMITTERS: Switch = { signal: 'ship.power.shield_emitters', label: 'Emitters' };
const WEAPONS: Switch = { signal: 'control.power.weapons', label: 'Weapons' };
const THRUSTERS: Switch = { signal: 'control.power.thrusters', label: 'Thrust' };
const COOLERS: Switch = { signal: 'ship.power.coolers', label: 'Coolers' };
const SENSORS: Switch = { signal: 'ship.power.sensors', label: 'Sensors' };
const LIFE: Switch = { signal: 'ship.power.life_support', label: 'Life sup.' };
const GRAVITY: Switch = { signal: 'ship.power.gravity_generators', label: 'Gravity' };

// The ship's main switch is left out: its state is not confirmed and would read UNKNOWN for good
// (PWR among the warning lights says it).
const SIX = [SHIELDS, WEAPONS, THRUSTERS, COOLERS, SENSORS, LIFE];
const EIGHT = [SHIELDS, WEAPONS, THRUSTERS, COOLERS, EMITTERS, SENSORS, LIFE, GRAVITY];
const switches = (items: Switch[], columns: number, at: Rect = [0, 0, 24, 24]): LampsEl => ({ kind: 'lamps', at, size: 'xl', columns, items: items.map((i) => ({ ...i, map: { ON: 'On', OFF: 'Off' } })) });

const shieldsKey = (at: Rect): ButtonEl => ({ kind: 'button', at, action: 'v_power_toggle_shields', icon: 'shield-check' });
const weaponsKey = (at: Rect): ButtonEl => ({ kind: 'button', at, action: 'v_power_toggle_weapons', icon: 'crosshair' });

// ---- Switched off ---------------------------------------------------------------------------------

const isOff = (s: Switch): Rule => ({ signal: s.signal, is: 'OFF' });
const notOff = (s: Switch): Rule => ({ signal: s.signal, not: 'OFF' });
/** Off that counts: in NAV the shields rest by design; gravity generators read off in every ship. */
const PLAIN = [WEAPONS, THRUSTERS, COOLERS, SENSORS, LIFE];
const NOT_NAV: Rule = { signal: 'control.master_mode', not: 'NAV' };
const shieldPart = (s: Switch): Rule => ({ all: [isOff(s), NOT_NAV] });
const ANY_OFF: Rule = { any: [...PLAIN.map(isOff), { all: [{ any: [isOff(SHIELDS), isOff(EMITTERS)] }, NOT_NAV] }] };
const SHIELDS_FINE: Rule = { any: [NAV, { all: [notOff(SHIELDS), notOff(EMITTERS)] }] };
const WORD: Readonly<Record<string, string>> = { [THRUSTERS.signal]: 'Thrusters', [LIFE.signal]: 'Life support', [EMITTERS.signal]: 'Shield emitters' };

/**
 * One system off: its name, large. More than one: the names of those, each always in the same
 * place; never a name of a system that is on, which under this title would read as off. None: "All
 * on", or that only NAV rests the shields. In a gunner's or a crew seat the switches are the pilot's.
 */
const switchedOff = (columns: number): Element[] => {
  const all: Rect = [0, 0, 24, 24];
  const one = (s: Switch, when: Rule) => ({ when, elements: [{ kind: 'readout', at: all, size: 'xl', signal: s.signal, label: 'Off now', map: { OFF: WORD[s.signal] ?? s.label }, tones: [{ is: 'OFF', tone: 'warn' }] } satisfies ReadoutEl] });
  const order = [SHIELDS, WEAPONS, THRUSTERS, COOLERS, EMITTERS, SENSORS, LIFE];
  const rows = Math.ceil(order.length / columns);
  const w = Math.floor(24 / columns);
  const h = Math.floor(24 / rows);
  const board = order.map(
    (s, i) => ({ kind: 'readout', at: [(i % columns) * w, Math.floor(i / columns) * h, w, h], size: 'l', signal: s.signal, map: { OFF: s.label }, tones: [{ is: 'OFF', tone: 'warn' }], show: s === SHIELDS || s === EMITTERS ? shieldPart(s) : isOff(s) }) satisfies ReadoutEl,
  );
  return [
    {
      kind: 'stack',
      at: all,
      cases: [
        {
          when: { any: [{ signal: 'game.mode', is: 'gunner' }, { signal: 'game.mode', is: 'crew' }] },
          elements: [{ kind: 'readout', at: all, size: 'l', signal: 'game.mode', label: 'Power', map: { gunner: 'Pilot seat only', crew: 'Pilot seat only' } }],
        },
        {
          when: ANY_OFF,
          elements: [
            {
              kind: 'stack',
              at: all,
              cases: [
                one(SHIELDS, { all: [shieldPart(SHIELDS), ...PLAIN.map(notOff)] }),
                one(EMITTERS, { all: [shieldPart(EMITTERS), ...PLAIN.map(notOff)] }),
                ...PLAIN.map((s) => one(s, { all: [isOff(s), SHIELDS_FINE, ...PLAIN.filter((x) => x !== s).map(notOff)] })),
              ],
              else: board,
            },
          ],
        },
        {
          when: { all: [NAV, { any: [isOff(SHIELDS), isOff(EMITTERS)] }] },
          elements: [{ kind: 'readout', at: all, size: 'xl', signal: 'control.master_mode', label: 'NAV rests the shields', map: { NAV: 'All else on' }, tones: [{ is: 'NAV', tone: 'ok' }] }],
        },
      ],
      else: [{ kind: 'readout', at: all, size: 'xl', signal: THRUSTERS.signal, label: 'Power', map: { ON: 'All on' }, tones: [{ is: 'ON', tone: 'ok' }] }],
    },
  ];
};

// ---- Trends ---------------------------------------------------------------------------------------

/** One row or tile of the trends: the figure now, and its line over a base line at zero. */
const trend = (l: Level, [x, y, w, h]: Rect, wide: number): Element[] => [
  figureOf(l, [x, y, wide, h]),
  line(l, [x + wide, y + 1, w - wide, h - 2]),
  { kind: 'frame', at: [x + wide, y + h - 1, w - wide, 1], edge: 'top' },
];
/** The same in a narrow tile: the figure above its line. */
const trendStacked = (l: Level, y: number): Element[] => [figureOf(l, [0, y, 24, 3]), line(l, [0, y + 3, 24, 2]), { kind: 'frame', at: [0, y + 5, 24, 1], edge: 'top' }];
const TRENDS = [hull, shield, hydrogen, quantum];

export default panels({
  id: 'systems',
  label: 'Ship systems',
  order: 30,
  panels: {
    'builtin-fuel': {
      name: 'Fuel',
      title: 'Fuel',
      size: { default: [6, 4], min: [4, 3], max: [12, 6] },
      needs: inShip,
      elements: [tank(bar, [0, 0, 24, 12]), bar(quantum, [0, 12, 24, 12])],
      shapes: { strip: { elements: [tank(bar, [0, 0, 11, 24]), bar(quantum, [13, 0, 11, 24])] }, column: { elements: [tank(bar, [0, 6, 24, 6]), bar(quantum, [0, 12, 24, 6])] } },
    },
    'builtin-hull': {
      name: 'Hull',
      size: { default: [4, 5], min: [4, 4], max: [8, 10] },
      needs: inShip,
      elements: [{ kind: 'gauge', at: [0, 0, 24, 24], size: 'l', signal: 'ship.hull', sweep: 270, tones: HULL }],
      shapes: { strip: { elements: [{ kind: 'bar', at: [0, 0, 24, 24], size: 'xl', signal: 'ship.hull', tones: HULL }] } },
    },
    'builtin-reserves-large': {
      name: 'Reserves, large',
      title: 'Reserves',
      size: { default: [14, 6], min: [12, 5], max: [24, 12] },
      needs: inShip,
      elements: [ring(hull, [0, 0, 9, 24], 'xl'), shieldRing([9, 0, 7, 12]), tank(ring, [16, 0, 8, 12]), ring(boost, [9, 12, 7, 12]), ring(quantum, [16, 12, 8, 12])],
      shapes: {
        strip: { elements: [ring(hull, [0, 0, 6, 18]), shieldRing([6, 0, 6, 18]), tank(ring, [12, 0, 6, 18]), ring(quantum, [18, 0, 6, 18]), bar(boost, [0, 18, 24, 6])] },
        tall: { elements: [ring(hull, [0, 0, 24, 10], 'xl'), shieldRing([0, 10, 12, 7]), tank(ring, [12, 10, 12, 7]), ring(boost, [0, 17, 12, 7]), ring(quantum, [12, 17, 12, 7])] },
        column: { elements: [ring(hull, [0, 0, 24, 8], 'xl'), shieldRing([0, 8, 24, 4]), tank(ring, [0, 12, 24, 4]), ring(boost, [0, 16, 24, 4]), ring(quantum, [0, 20, 24, 4])] },
      },
    },
    'builtin-lamps': {
      name: 'System lamps',
      title: 'Warning lights',
      size: { default: [10, 4], min: [8, 3], max: [24, 6] },
      needs: inShip,
      elements: [lights(5)],
      shapes: { tall: { elements: [lights(2)] }, column: { elements: [lights(1)] } },
    },
    'builtin-power': {
      name: 'Power',
      title: 'Power',
      size: { default: [7, 4], min: [7, 3], max: [12, 5] },
      needs: inShip,
      elements: [switches(SIX, 3)],
      shapes: { tall: { elements: [switches(SIX, 2)] }, column: { elements: [switches(SIX, 1)] } },
    },
    'builtin-power-large': {
      name: 'Power, large',
      title: 'Power',
      size: { default: [12, 6], min: [10, 5], max: [24, 8] },
      needs: inShip,
      elements: [switches(EIGHT, 4, [0, 0, 24, 15]), shieldsKey([0, 16, 12, 8]), weaponsKey([12, 16, 12, 8])],
      shapes: {
        strip: { elements: [switches(EIGHT, 4, [0, 0, 18, 24]), shieldsKey([18, 0, 6, 12]), weaponsKey([18, 12, 6, 12])] },
        tall: { elements: [switches(EIGHT, 2, [0, 0, 24, 17]), shieldsKey([0, 18, 12, 6]), weaponsKey([12, 18, 12, 6])] },
        column: { elements: [switches(EIGHT, 1, [0, 0, 24, 18]), shieldsKey([0, 18, 24, 3]), weaponsKey([0, 21, 24, 3])] },
      },
    },
    'builtin-switched-off': {
      name: 'Switched off',
      title: 'Switched off',
      size: { default: [8, 3], min: [8, 2], max: [16, 5] },
      needs: inShip,
      elements: switchedOff(4),
      shapes: { strip: { elements: switchedOff(4) }, tall: { elements: switchedOff(2) }, column: { elements: switchedOff(1) } },
    },
    'builtin-trends': {
      name: 'Trends',
      title: 'Last 10 minutes',
      size: { default: [10, 6], min: [8, 5], max: [24, 10] },
      needs: inShip,
      elements: TRENDS.flatMap((l, i) => trend(l, [0, i * 6, 24, 6], 8)),
      shapes: {
        strip: { elements: TRENDS.flatMap((l, i) => trend(l, [(i % 2) * 12, i < 2 ? 0 : 12, i % 2 ? 12 : 11, 12], 7)) },
        tall: { elements: TRENDS.flatMap((l, i) => trendStacked(l, i * 6)) },
        column: { elements: TRENDS.flatMap((l, i) => trendStacked(l, i * 6)) },
      },
    },
  },
});
