/**
 * Built-in panels: ship systems (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): what is
 * left (rings and bars), the warning lights, the power switches, what is switched off in words, and
 * the last ten minutes. Read-only data; one author at a time owns this file.
 *
 * Tones start where the alert rules do (alerts.default.json). Those say "at or below" and a tone says
 * "below"; the levels move in steps of 0.01, so a tone's limit is one step above the rule's.
 */
import type { BarEl, ButtonEl, ChartEl, Element, GaugeEl, LampsEl, ReadoutEl, Rect, StackEl, TextSize } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { inShip, panels, pilotSeat } from '../_panels.ts';

const HULL: GaugeEl['tones'] = [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }];
const SHIELD: GaugeEl['tones'] = [{ below: 0.01, tone: 'danger' }, { below: 0.26, tone: 'warn' }];
const HYDROGEN: GaugeEl['tones'] = [{ below: 0.11, tone: 'danger' }, { below: 0.21, tone: 'warn' }];
/** Exactly nothing: a ship without a quantum drive reads so for good, so it is muted, not an alarm. */
const QUANTUM: GaugeEl['tones'] = [{ is: 0, tone: 'dim' }, { below: 0.21, tone: 'warn' }];
const BOOST: GaugeEl['tones'] = [{ below: 0.26, tone: 'warn' }];

const hull = { signal: 'ship.hull', label: 'Hull', tones: HULL };
/** The hull and the shields flash on a hit; not in a chart, which has no such field. */
const hullHit = { ...hull, hit: true };
const shield = { signal: 'ship.shield', label: 'Shields', tones: SHIELD };
const hydrogen = { signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: HYDROGEN };
const quantum = { signal: 'ship.fuel.quantum', label: 'Quantum', tones: QUANTUM };
const boost = { signal: 'ship.boost', label: 'Boost', tones: BOOST };
type Level = { signal: string; label: string; tones: GaugeEl['tones']; hit?: boolean };

const ring = (l: Level, at: Rect, size: TextSize = 'l'): GaugeEl => ({ kind: 'gauge', ...l, at, size, sweep: 270 });
const bar = (l: Level, at: Rect, size: TextSize = 'l'): BarEl => ({ kind: 'bar', ...l, at, size });

const NAV: Rule = { signal: 'control.master_mode', is: 'NAV' };
const SHIELDS_OFF: Rule = { signal: 'control.power.shields', is: 'OFF' };

/** The shields' ring; it stays while their generators are off, and says so (muted in NAV, which rests them by design). */
const shieldRing = (at: Rect): StackEl => {
  const off = (tone: 'dim' | 'danger'): GaugeEl => ring({ ...shield, label: 'Shields off', tones: [{ below: 2, tone }] }, at);
  return { kind: 'stack', at, cases: [{ when: { all: [SHIELDS_OFF, NAV] }, elements: [off('dim')] }, { when: SHIELDS_OFF, elements: [off('danger')] }], else: [ring({ ...shield, hit: true }, at)] };
};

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
  ...([['pwr', 'Power'], ['wpn', 'Weapons'], ['thr', 'Thrust'], ['shld', 'Shields'], ['cool', 'Cooling'], ['qdrv', 'Quantum'], ['radr', 'Radar']] as const).map(([k, label]) => ({ signal: `ship.lamp.${k}`, label, map: SYSTEM })),
  ...([['prox', 'Near'], ['hit', 'Hit'], ['misl', 'Missile']] as const).map(([k, label]) => ({ signal: `ship.lamp.${k}`, label, map: THREAT })),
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

const MAIN: Switch = { signal: 'control.power.main', label: 'Main' };
// The game does not confirm the main switch on every ship: its lamp says UNKNOWN until it does.
const SIX = [MAIN, SHIELDS, WEAPONS, THRUSTERS, COOLERS, SENSORS];
const NINE = [MAIN, SHIELDS, WEAPONS, THRUSTERS, COOLERS, EMITTERS, SENSORS, LIFE, GRAVITY];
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
  const one = (s: Switch, when: Rule) => ({ when, elements: [{ kind: 'readout', at: all, size: 'xl', signal: s.signal, label: 'Off now', map: { OFF: WORD[s.signal] ?? s.label }, tones: [{ is: 'OFF', tone: 'danger' }] } satisfies ReadoutEl] });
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
          elements: [{ kind: 'readout', at: all, size: 'xl', signal: 'control.master_mode', label: 'NAV rests the shields', map: { NAV: 'All else on' } }],
        },
      ],
      else: [{ kind: 'readout', at: all, size: 'xl', signal: THRUSTERS.signal, label: 'Power', map: { ON: 'All on' } }],
    },
  ];
};

// ---- Trends ---------------------------------------------------------------------------------------

/** Two charts of two: what a fight takes, what a flight takes. One scale, 0 to 100 %. */
const chart = (lines: readonly Level[], at: Rect): ChartEl => ({ kind: 'chart', at, items: lines.map(({ signal, label }) => ({ signal, label })), window_s: 600 });
const trends = (a: Rect, b: Rect): Element[] => [chart([hull, shield], a), chart([hydrogen, quantum], b)];

export default panels({
  id: 'systems',
  label: 'Ship systems',
  order: 30,
  panels: {
    'builtin-fuel': {
      name: 'Fuel',
      title: 'Fuel',
      size: { default: [8, 4], min: [7, 3], max: [12, 6] },
      needs: inShip,
      elements: [tank(bar, [0, 0, 24, 12]), bar(quantum, [0, 12, 24, 12])],
      shapes: { strip: { elements: [tank(bar, [0, 0, 11, 24]), bar(quantum, [13, 0, 11, 24])] }, column: { elements: [tank(bar, [0, 6, 24, 6]), bar(quantum, [0, 12, 24, 6])] } },
    },
    'builtin-hull': {
      name: 'Hull',
      size: { default: [4, 5], min: [4, 4], max: [8, 10] },
      needs: inShip,
      elements: [{ kind: 'gauge', at: [0, 0, 24, 24], size: 'l', signal: 'ship.hull', sweep: 270, tones: HULL, hit: true }],
      shapes: { strip: { elements: [{ kind: 'bar', at: [0, 0, 24, 24], size: 'xl', signal: 'ship.hull', tones: HULL, hit: true }] } },
    },
    'builtin-reserves-large': {
      name: 'Reserves, large',
      title: 'Reserves',
      size: { default: [14, 6], min: [12, 5], max: [24, 12] },
      needs: inShip,
      elements: [ring(hullHit, [0, 0, 9, 24], 'xl'), shieldRing([9, 0, 7, 12]), tank(ring, [16, 0, 8, 12]), ring(boost, [9, 12, 7, 12]), ring(quantum, [16, 12, 8, 12])],
      shapes: {
        strip: { elements: [ring(hullHit, [0, 0, 6, 18]), shieldRing([6, 0, 6, 18]), tank(ring, [12, 0, 6, 18]), ring(quantum, [18, 0, 6, 18]), bar(boost, [0, 18, 24, 6])] },
        tall: { elements: [ring(hullHit, [0, 0, 24, 10], 'xl'), shieldRing([0, 10, 12, 7]), tank(ring, [12, 10, 12, 7]), ring(boost, [0, 17, 12, 7]), ring(quantum, [12, 17, 12, 7])] },
        column: { elements: [ring(hullHit, [0, 0, 24, 8], 'xl'), shieldRing([0, 8, 24, 4]), tank(ring, [0, 12, 24, 4]), ring(boost, [0, 16, 24, 4]), ring(quantum, [0, 20, 24, 4])] },
      },
    },
    'builtin-lamps': {
      name: 'System lamps',
      title: 'Warning lights',
      size: { default: [12, 4], min: [12, 4], max: [24, 6] },
      needs: inShip,
      elements: [lights(5)],
      shapes: { tall: { elements: [lights(2)] }, column: { elements: [lights(1)] } },
    },
    'builtin-power': {
      name: 'Power',
      title: 'Power',
      size: { default: [8, 4], min: [8, 4], max: [12, 5] },
      needs: inShip,
      elements: [switches(SIX, 3)],
      shapes: { tall: { elements: [switches(SIX, 2)] }, column: { elements: [switches(SIX, 1)] } },
    },
    'builtin-power-large': {
      name: 'Power, large',
      title: 'Power',
      size: { default: [12, 6], min: [10, 5], max: [24, 8] },
      needs: pilotSeat,
      elements: [switches(NINE, 3, [0, 0, 24, 15]), shieldsKey([0, 16, 12, 8]), weaponsKey([12, 16, 12, 8])],
      shapes: {
        strip: { elements: [switches(NINE, 3, [0, 0, 18, 24]), shieldsKey([18, 0, 6, 12]), weaponsKey([18, 12, 6, 12])] },
        tall: { elements: [switches(NINE, 3, [0, 0, 24, 17]), shieldsKey([0, 18, 12, 6]), weaponsKey([12, 18, 12, 6])] },
        column: { elements: [switches(NINE, 1, [0, 0, 24, 18]), shieldsKey([0, 18, 24, 3]), weaponsKey([0, 21, 24, 3])] },
      },
    },
    'builtin-switched-off': {
      name: 'What is off',
      title: 'Power',
      size: { default: [8, 4], min: [8, 4], max: [24, 5] },
      needs: inShip,
      elements: switchedOff(4),
      shapes: { strip: { elements: switchedOff(4) }, tall: { elements: switchedOff(2) }, column: { elements: switchedOff(1) } },
    },
    'builtin-trends': {
      name: 'Trends',
      title: 'Last 10 minutes',
      size: { default: [10, 6], min: [8, 5], max: [24, 10] },
      needs: inShip,
      elements: trends([0, 0, 24, 12], [0, 12, 24, 12]),
      shapes: { strip: { elements: trends([0, 0, 12, 24], [12, 0, 12, 24]) } },
    },
  },
});
