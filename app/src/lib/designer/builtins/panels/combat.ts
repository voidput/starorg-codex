/**
 * Built-in panels: combat (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Threats
 * first: one large word for the worst thing going on, quiet while there is none. Shield faces are
 * front, back, left, right. A value the game does not send says so: no panel here calls it clear.
 * Read-only data; one author at a time owns this file.
 */
import type { ButtonEl, Element, GaugeEl, LampsEl, ReadoutEl, Rect, ShieldEl, StackEl, TextSize, ToneRule } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { inShip, panels } from '../_panels.ts';

// The limits of the alert rules (alerts.default.json); under 10 % the shield diagram's own red.
const SHIELD: ToneRule[] = [{ below: 0.1, tone: 'danger' }, { below: 0.25, tone: 'warn' }];
const HULL: ToneRule[] = [{ below: 0.25, tone: 'danger' }, { below: 0.5, tone: 'warn' }];

const faces = { kind: 'shield', signal: 'ship.shield.faces' } satisfies Omit<ShieldEl, 'at'>;
const hull = { kind: 'gauge', signal: 'ship.hull', label: 'Hull', sweep: 270, tones: HULL } satisfies Omit<GaugeEl, 'at'>;

/** The shield total; switched off (as NAV mode does) it says so quietly, lost emitters loudly. */
function total(at: Rect, size: TextSize, align: ReadoutEl['align'] = 'start', label = 'Total', bar = false): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'control.power.shields', is: 'OFF' }, elements: [{ kind: 'readout', at, size, align, signal: 'control.power.shields', label, map: { OFF: 'Off' }, tones: [{ is: 'OFF', tone: 'dim' }] }] },
      { when: { signal: 'ship.power.shield_emitters', is: 'OFF' }, elements: [{ kind: 'readout', at, size, align, signal: 'ship.power.shield_emitters', label: 'Emitters', map: { OFF: 'Lost' }, tones: [{ is: 'OFF', tone: 'danger' }] }] },
    ],
    else: [bar ? { kind: 'bar', at, size, signal: 'ship.shield', label, tones: SHIELD } : { kind: 'readout', at, size, align, signal: 'ship.shield', label, format: 'percent', tones: SHIELD }],
  };
}

// Alerts, not switches: dark while all is well, so what is lit is what is wrong.
const SHIELD_STATE: LampsEl['items'] = [
  { signal: 'alert.shield_face_down', label: 'Faces', map: { active: 'Down', clear: 'All up' } },
  { signal: 'alert.shield_emitters_lost', label: 'Emitters', map: { active: 'Lost', clear: 'OK' } },
];
const shieldState = (at: Rect, columns: number): LampsEl => ({ kind: 'lamps', at, size: 'l', columns, items: SHIELD_STATE });

const ALSO: LampsEl['items'] = [
  { signal: 'alert.hit_warning', label: 'Hits', map: { active: 'Taking', clear: 'Clear' } },
  { signal: 'alert.proximity_warning', label: 'Prox', map: { active: 'Close', clear: 'Clear' } },
];
/**
 * The worst threat now in one or two words at `at`, the smaller ones as lamps at `rest`. A missile
 * on its way takes the whole panel: the word, and one solid light where the lamps were.
 */
function threat(at: Rect, rest: Rect, columns: number, short = false): StackEl {
  const say = (signal: string, active: string): Element => ({ kind: 'readout', at, size: 'xl', signal, label: 'Threat', icon: 'triangle-alert', map: { active } });
  const lamps: LampsEl = { kind: 'lamps', at: rest, size: 'l', columns, items: ALSO };
  const on = (signal: string, active: string, beside: Element = lamps): StackEl['cases'][number] => ({ when: { signal, is: true }, elements: [say(signal, active), beside] });
  return {
    kind: 'stack',
    at: [0, 0, 24, 24],
    cases: [
      on('alert.missile_incoming', short ? 'MISSILE' : 'MISSILE INBOUND', { kind: 'lamp', at: rest, size: 'xl', signal: 'alert.missile_incoming', label: 'Act now', icon: 'triangle-alert', map: { active: 'INBOUND' } }),
      on('alert.missile_locked', short ? 'Locked' : 'Missile locked'),
      on('alert.missile_lock', short ? 'Lock' : 'Lock warning'),
      on('alert.hit_warning', short ? 'Hits' : 'Taking hits'),
      on('alert.proximity_warning', short ? 'Close' : 'Proximity'),
    ],
    else: [{ kind: 'readout', at, size: 'l', signal: 'alert.missile_incoming', label: 'Missiles', map: { clear: 'None' }, tones: [{ is: false, tone: 'dim' }] }, lamps],
  };
}

// The counters belong to the pilot's seat: a gunner's or crew seat always reads 0, which is no warning.
const NOT_PILOT: Rule = { any: [{ signal: 'game.mode', is: 'gunner' }, { signal: 'game.mode', is: 'crew' }] };
const EMPTY: ToneRule[] = [{ is: 0, tone: 'warn' }];
function counters(at: Rect, decoys: Rect, noise: Rect, size: TextSize = 'l'): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [{ when: NOT_PILOT, elements: [{ kind: 'readout', at, signal: 'game.mode', label: 'Decoys and noise', map: { gunner: 'With the pilot', crew: 'With the pilot' }, tones: [{ is: 'gunner', tone: 'dim' }, { is: 'crew', tone: 'dim' }] }] }],
    else: [
      { kind: 'readout', at: decoys, size, signal: 'ship.countermeasures.decoy', label: 'Decoys', format: 'int', tones: EMPTY },
      { kind: 'readout', at: noise, size, signal: 'ship.countermeasures.noise', label: 'Noise', format: 'int', tones: EMPTY },
    ],
  };
}

/** Fewer ready than fitted, for two to eight guns (a rule compares with a number, not with a signal). */
const SOME_READY: Rule = { any: [2, 3, 4, 5, 6, 7, 8].map((n): Rule => ({ all: [{ signal: 'ship.guns.total', is: n }, { signal: 'ship.guns.ready', below: n }] })) };
function gunsReady(at: Rect, ready: Rect, fitted: Rect): StackEl {
  const figures = (tones?: ToneRule[]): Element[] => [
    { kind: 'readout', at: ready, size: 'xl', signal: 'ship.guns.ready', label: 'Ready', format: 'int', ...(tones ? { tones } : {}) },
    { kind: 'readout', at: fitted, size: 'l', signal: 'ship.guns.total', label: 'Fitted', format: 'int' },
  ];
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'ship.guns.total', is: 0 }, elements: [{ kind: 'readout', at, size: 'l', signal: 'ship.guns.total', label: 'Guns fitted', format: 'int', tones: [{ is: 0, tone: 'dim' }] }] },
      // NAV mode puts the guns away: nothing is wrong.
      { when: { signal: 'control.master_mode', is: 'NAV' }, elements: figures([{ above: -1, tone: 'dim' }]) },
      { when: { signal: 'ship.guns.ready', is: 0 }, elements: figures([{ is: 0, tone: 'danger' }]) },
      { when: SOME_READY, elements: figures([{ above: 0, tone: 'warn' }]) },
    ],
    else: figures(),
  };
}
type Setting = Omit<ReadoutEl, 'at'>;
const WEAPONS: Setting = { kind: 'readout', signal: 'control.power.weapons', label: 'Weapons', map: { ON: 'On', OFF: 'Off' }, tones: [{ is: 'OFF', tone: 'warn' }] };
const GIMBALS: Setting = { kind: 'readout', signal: 'control.weapons.gimbals', label: 'Gimbals', map: { FREE: 'Free', LOCKED: 'Locked' } };
const GUN_STATE: readonly Setting[] = [
  WEAPONS,
  GIMBALS,
  { kind: 'readout', signal: 'control.weapons.pip_lag', label: 'Pip', map: { LEAD: 'Lead', LAG: 'Lag' } },
  { kind: 'readout', signal: 'control.light_amp', label: 'Light amp', map: { ON: 'On', OFF: 'Off' } },
];
/** The four settings in `columns`, inside `at` (its sides divide evenly). */
function gunState([x, y, w, h]: Rect, columns: number): ReadoutEl[] {
  const cw = w / columns;
  const ch = h / Math.ceil(GUN_STATE.length / columns);
  return GUN_STATE.map((g, i) => ({ at: [x + (i % columns) * cw, y + Math.floor(i / columns) * ch, cw, ch], ...g }));
}

type Key = Omit<ButtonEl, 'at' | 'kind'>;
/** Shields and weapons switch on only: a hand brushing the screen in a fight never drops them. */
const PILOT_KEYS: readonly Key[] = [
  { action: 'v_set_guns_mode', label: 'Set guns mode', icon: 'crosshair' },
  { action: 'v_weapon_gimbals_state_toggle', label: 'Gimbals lock / unlock', icon: 'locate-fixed' },
  { action: 'v_master_mode_set_scm', label: 'SCM mode', icon: 'swords' },
  { action: 'v_power_set_shields_on', label: 'Shields on', icon: 'shield-check' },
  { action: 'v_power_set_weapons_on', label: 'Weapons on', icon: 'zap' },
  { action: 'v_weapon_staggered_fire_toggle', label: 'Stagger on / off', icon: 'sparkles' },
];
const GUNNER_KEYS: readonly Key[] = [
  { action: 'v_set_guns_mode', label: 'Set guns mode', icon: 'crosshair' },
  { action: 'v_weapon_gimbals_state_toggle', label: 'Gimbals lock / unlock', icon: 'locate-fixed' },
  { action: 'v_invoke_ping', label: 'Radar ping', icon: 'radio' },
  { action: 'v_set_scan_mode', label: 'Set scan mode', icon: 'scan-search' },
  { action: 'v_power_set_shields_on', label: 'Shields on', icon: 'shield-check' },
  { action: 'v_power_set_weapons_on', label: 'Weapons on', icon: 'zap' },
];
/** The keys in 2 or 3 columns, row by row. */
const grid = (list: readonly Key[], columns: 2 | 3): ButtonEl[] => {
  const [w, h] = [24 / columns, (24 * columns) / list.length];
  return list.map((k, i) => ({ kind: 'button', at: [(i % columns) * w, Math.floor(i / columns) * h, w, h], ...k }));
};
const stacked = (list: readonly Key[]): ButtonEl[] => list.map((k, i) => ({ kind: 'button', at: [0, i * 4, 24, 4], ...k }));

export default panels({
  id: 'combat',
  label: 'Combat',
  order: 40,
  panels: {
    'builtin-threats': {
      name: 'Threats',
      title: 'Threats',
      size: { default: [12, 4], min: [8, 3], max: [24, 7] },
      needs: inShip,
      elements: [threat([0, 0, 24, 14], [0, 14, 24, 10], 2)],
      shapes: {
        strip: { elements: [threat([0, 0, 16, 24], [16, 0, 8, 24], 1, true)] },
        desk: { elements: [threat([0, 0, 24, 14], [0, 14, 24, 10], 2, true)] },
        tall: { elements: [threat([0, 0, 24, 14], [0, 14, 24, 10], 1, true)] },
        column: { elements: [threat([0, 0, 24, 12], [0, 12, 24, 12], 1, true)] },
      },
    },
    'builtin-shields': {
      name: 'Shields',
      title: 'Shields',
      size: { default: [5, 6], min: [4, 4], max: [10, 10] },
      needs: inShip,
      elements: [{ ...faces, at: [0, 0, 24, 14] }, total([0, 14, 24, 10], 'l', 'center')],
      shapes: {
        strip: { elements: [{ ...faces, at: [0, 0, 12, 24] }, total([13, 2, 11, 20], 'l')] },
        wide: { elements: [{ ...faces, at: [0, 0, 14, 24] }, total([15, 4, 9, 16], 'l')] },
        column: { elements: [{ ...faces, at: [0, 2, 24, 13] }, total([0, 15, 24, 7], 'l', 'center')] },
      },
    },
    'builtin-shields-large': {
      name: 'Shields, large',
      title: 'Shields',
      size: { default: [10, 7], min: [9, 5], max: [16, 12] },
      needs: inShip,
      elements: [{ ...faces, at: [0, 0, 14, 24] }, total([15, 0, 9, 10], 'xl'), shieldState([15, 11, 9, 13], 1)],
      shapes: {
        strip: { elements: [{ ...faces, at: [0, 0, 10, 24] }, total([10, 0, 7, 24], 'xl'), shieldState([17, 0, 7, 24], 1)] },
        desk: { elements: [{ ...faces, at: [0, 0, 24, 14] }, total([0, 14, 13, 10], 'xl'), shieldState([13, 14, 11, 10], 1)] },
        tall: { elements: [{ ...faces, at: [0, 0, 24, 13] }, total([0, 13, 24, 5], 'xl', 'center'), shieldState([0, 18, 24, 6], 1)] },
        column: { elements: [{ ...faces, at: [0, 0, 24, 9] }, total([0, 9, 24, 5], 'xl', 'center'), shieldState([0, 14, 24, 10], 1)] },
      },
    },
    'builtin-defence': {
      name: 'Defence',
      title: 'Defence',
      size: { default: [12, 6], min: [10, 4], max: [24, 10] },
      needs: inShip,
      elements: [
        { ...faces, at: [0, 0, 9, 17] },
        total([0, 17, 9, 7], 'l', 'center', 'Shields'),
        { ...hull, size: 'l', at: [9, 1, 9, 22] },
        counters([18, 0, 6, 24], [18, 1, 6, 11], [18, 12, 6, 11]),
      ],
      shapes: {
        strip: {
          elements: [
            { ...faces, at: [0, 0, 6, 24] },
            total([7, 1, 10, 11], 'l', 'start', 'Shields', true),
            { kind: 'bar', at: [7, 13, 10, 11], size: 'l', signal: 'ship.hull', label: 'Hull', tones: HULL },
            counters([18, 0, 6, 24], [18, 0, 6, 12], [18, 12, 6, 12]),
          ],
        },
        desk: { elements: [{ ...faces, at: [0, 0, 12, 13] }, { ...hull, size: 'l', at: [12, 0, 12, 13] }, total([1, 15, 8, 8], 'l', 'start', 'Shields'), counters([10, 15, 14, 8], [10, 15, 7, 8], [17, 15, 7, 8])] },
        tall: { elements: [{ ...faces, at: [0, 0, 24, 10] }, total([1, 10, 22, 4], 'l', 'center', 'Shields'), { ...hull, size: 'l', at: [0, 14, 12, 10] }, counters([13, 14, 11, 10], [13, 14, 11, 5], [13, 19, 11, 5])] },
        column: { elements: [{ ...faces, at: [0, 0, 24, 7] }, total([0, 7, 24, 3], 'l', 'center', 'Shields'), { ...hull, size: 'l', at: [0, 10, 24, 7] }, counters([0, 18, 24, 6], [0, 18, 24, 3], [0, 21, 24, 3])] },
      },
    },
    'builtin-guns': {
      name: 'Guns',
      title: 'Guns',
      size: { default: [10, 4], min: [8, 3], max: [16, 5] },
      needs: inShip,
      elements: [gunsReady([0, 0, 24, 14], [0, 0, 14, 14], [14, 0, 10, 14]), ...gunState([0, 14, 24, 10], 4)],
      shapes: {
        strip: { elements: [gunsReady([0, 0, 11, 24], [0, 0, 6, 24], [6, 0, 5, 24]), { ...WEAPONS, at: [11, 0, 7, 24] }, { ...GIMBALS, at: [18, 0, 6, 24] }] },
        wide: { elements: [gunsReady([0, 0, 12, 24], [0, 0, 6, 24], [6, 0, 6, 24]), ...gunState([12, 0, 12, 24], 2)] },
        desk: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 14, 12], [14, 0, 10, 12]), ...gunState([0, 12, 24, 12], 2)] },
        tall: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 24, 7], [0, 7, 24, 5]), ...gunState([0, 12, 24, 12], 1)] },
        column: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 24, 7], [0, 7, 24, 5]), ...gunState([0, 12, 24, 12], 1)] },
      },
    },
    'builtin-countermeasures': {
      name: 'Countermeasures',
      title: 'Countermeasures',
      size: { default: [6, 3], min: [5, 2], max: [12, 4] },
      needs: inShip,
      elements: [counters([0, 0, 24, 24], [0, 0, 12, 24], [12, 0, 12, 24])],
      shapes: {
        strip: { elements: [counters([0, 0, 24, 24], [0, 0, 12, 24], [12, 0, 12, 24], 'xl')] },
        tall: { elements: [counters([0, 0, 24, 24], [0, 0, 24, 12], [0, 12, 24, 12])] },
        column: { elements: [counters([0, 0, 24, 24], [0, 0, 24, 12], [0, 12, 24, 12])] },
      },
    },
    'builtin-combat-actions': {
      name: 'Combat actions',
      title: 'Actions',
      size: { default: [12, 5], min: [12, 4], max: [24, 6] },
      needs: inShip,
      elements: grid(PILOT_KEYS, 2),
      shapes: { strip: { elements: grid(PILOT_KEYS, 3) }, tall: { elements: stacked(PILOT_KEYS) }, column: { elements: stacked(PILOT_KEYS) } },
    },
    'builtin-gunner-actions': {
      name: 'Gunner actions',
      title: 'Actions',
      size: { default: [12, 5], min: [12, 4], max: [24, 6] },
      needs: inShip,
      elements: grid(GUNNER_KEYS, 2),
      shapes: { strip: { elements: grid(GUNNER_KEYS, 3) }, tall: { elements: stacked(GUNNER_KEYS) }, column: { elements: stacked(GUNNER_KEYS) } },
    },
  },
});
