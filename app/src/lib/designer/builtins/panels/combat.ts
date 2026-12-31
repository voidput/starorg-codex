/**
 * Built-in panels: combat (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Threats
 * first: one large word for the worst thing going on, quiet while there is none. Shield faces are
 * front, back, left, right. A value the game does not send says so: no panel here calls it clear.
 * Read-only data; one author at a time owns this file.
 */
import type { BannerEl, ButtonEl, Element, ReadoutEl, Rect, ShieldEl, ShipEl, StackEl, TextSize, ToneRule } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { MISSILE_LAMP, gunSeat, inShip, panels, pilotSeat } from '../_panels.ts';

// The limits of the alert rules (alerts.default.json); under 10 % the shield diagram's own red. The
// rules say "at or below" and a tone says "below"; levels move in steps of 0.01, so one step above.
const SHIELD: ToneRule[] = [{ below: 0.1, tone: 'danger' }, { below: 0.26, tone: 'warn' }];
const HULL: ToneRule[] = [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }];

const faces = { kind: 'shield', signal: 'ship.shield.faces' } satisfies Omit<ShieldEl, 'at'>;
/** The ship from above: its shield faces round it, its hull as the fill. */
const ship = { kind: 'ship', signal: 'ship.shield.faces', hull: 'ship.hull' } satisfies Omit<ShipEl, 'at'>;
const hull = { kind: 'readout', signal: 'ship.hull', label: 'Hull', format: 'percent', size: 'xl', tones: HULL } satisfies Omit<ReadoutEl, 'at'>;

/** The shield total; switched off or without emitters it says so in red. */
function total(at: Rect, size: TextSize, align: ReadoutEl['align'] = 'start', label = 'Total'): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [
      // NAV mode rests them by design: quiet there.
      { when: { all: [{ signal: 'control.power.shields', is: 'OFF' }, { signal: 'control.master_mode', is: 'NAV' }] }, elements: [{ kind: 'readout', at, size, align, signal: 'control.power.shields', label, map: { OFF: 'Off in NAV' }, tones: [{ is: 'OFF', tone: 'dim' }] }] },
      { when: { signal: 'control.power.shields', is: 'OFF' }, elements: [{ kind: 'readout', at, size, align, signal: 'control.power.shields', label, map: { OFF: 'Off' }, tones: [{ is: 'OFF', tone: 'danger' }] }] },
      { when: { signal: 'ship.power.shield_emitters', is: 'OFF' }, elements: [{ kind: 'readout', at, size, align, signal: 'ship.power.shield_emitters', label: 'Emitters', map: { OFF: 'Lost' }, tones: [{ is: 'OFF', tone: 'danger' }] }] },
    ],
    else: [{ kind: 'readout', at, size, align, signal: 'ship.shield', label, format: 'percent', tones: SHIELD }],
  };
}

/**
 * The worst thing going on in one message; nothing at all while there is none. Said once: no lamp repeats it.
 * A lock is read from the missile lamp itself, which holds as long as the lock: the lock alerts fire
 * on the way in only, and after an evaded missile the lamp is back on MAJOR or MINOR without them.
 */
const threat: BannerEl = {
  kind: 'banner',
  at: [0, 0, 24, 24],
  items: [
    { when: { signal: 'alert.missile_incoming', is: true }, text: 'Missile inbound', note: 'Decoys', tone: 'danger' },
    { when: MISSILE_LAMP.locked, text: 'Missile locked', note: 'Evade', tone: 'danger' },
    { when: MISSILE_LAMP.warning, text: 'Lock warning', note: 'Break lock', tone: 'warn' },
    { when: { signal: 'alert.hit_warning', is: true }, text: 'Taking hits', note: 'Break off', tone: 'warn' },
    { when: { signal: 'alert.proximity_warning', is: true }, text: 'Too close', note: 'Steer clear', tone: 'warn' },
  ],
};

/** What the message rests on; any of them brings it up. */
const THREAT: Rule = { any: threat.items.map((i) => i.when) };
/**
 * Threats with the ship under them. While nothing threatens, the ship takes the whole panel instead
 * of an empty area; the missile lamp stays in words, so a lamp the game does not send reads as
 * missing and never as clear. A threat takes the upper part, and shields and hull stay below it.
 */
const LOCK = { kind: 'readout', signal: 'ship.lamp.misl', label: 'Missile lamp', map: { off: 'Clear', nominal: 'Clear', minor: 'Warning', major: 'Locked', unknown: 'Unknown' }, tones: [{ is: 'off', tone: 'dim' }, { is: 'nominal', tone: 'dim' }, { is: 'minor', tone: 'warn' }, { is: 'major', tone: 'danger' }] } satisfies Omit<ReadoutEl, 'at'>;
const threatsOver = (quiet: Element[], message: Rect, below: Element[]): Element[] => [{ kind: 'stack', at: [0, 0, 24, 24], cases: [{ when: THREAT, elements: [{ ...threat, at: message }, ...below] }], else: quiet }];
const THREATS_DOWN: { elements: Element[] } = {
  // One figure over the other: side by side their xl type outgrows half of a narrow tile.
  elements: threatsOver(
    [{ ...ship, at: [0, 0, 24, 10] }, total([1, 10, 23, 5], 'xl', 'start', 'Shields'), { ...hull, at: [1, 15, 23, 5] }, { ...LOCK, at: [1, 20, 23, 4] }],
    [0, 0, 24, 12],
    [total([1, 13, 23, 5], 'xl', 'start', 'Shields'), { ...hull, at: [1, 18, 23, 6] }],
  ),
};

// The counters belong to the pilot's seat: a gunner's or crew seat always reads 0, which is no warning.
const NOT_PILOT: Rule = { any: [{ signal: 'game.mode', is: 'gunner' }, { signal: 'game.mode', is: 'crew' }] };
const EMPTY: ToneRule[] = [{ is: 0, tone: 'danger' }];
function counters(at: Rect, decoys: Rect, noise: Rect, size: TextSize = 'l'): StackEl {
  return {
    kind: 'stack',
    at,
    cases: [{ when: NOT_PILOT, elements: [{ kind: 'readout', at, signal: 'game.mode', label: 'Decoys and noise', map: { gunner: 'With the pilot', crew: 'With the pilot' }, tones: [{ is: 'gunner', tone: 'dim' }, { is: 'crew', tone: 'dim' }] }] }],
    else: [
      { kind: 'readout', at: decoys, size, signal: 'ship.countermeasures.decoy', label: 'Decoys', format: 'int', tones: EMPTY },
      { kind: 'readout', at: noise, size, signal: 'ship.countermeasures.noise', label: 'Noise', format: 'int' },
    ],
  };
}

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
    ],
    else: figures(),
  };
}
/**
 * Every gun by its name, as large as the room allows, and one small "3 of 4" for the lot. Heat and
 * ammunition are not in the game's data.
 */
function gunCount(at: Rect, style: 'ring' | 'bar'): StackEl {
  const el = (tones?: ToneRule[]): Element => ({ kind: 'progress', at, signal: 'ship.guns.ready', goal_signal: 'ship.guns.total', label: 'Ready', style, ...(tones ? { tones } : {}) });
  return {
    kind: 'stack',
    at,
    cases: [
      { when: { signal: 'ship.guns.total', is: 0 }, elements: [{ kind: 'readout', at, signal: 'ship.guns.total', label: 'Guns fitted', format: 'int', tones: [{ is: 0, tone: 'dim' }] }] },
      // NAV mode puts the guns away: nothing is wrong.
      { when: { signal: 'control.master_mode', is: 'NAV' }, elements: [el([{ above: -1, tone: 'dim' }])] },
    ],
    else: [el([{ is: 0, tone: 'danger' }])],
  };
}
const gunNames = (at: Rect): Element => ({ kind: 'guns', size: 'xl', fill: true, at });
type Setting = Omit<ReadoutEl, 'at'>;
const WEAPONS: Setting = { kind: 'readout', signal: 'control.power.weapons', label: 'Weapons', map: { ON: 'On', OFF: 'Off' }, tones: [{ is: 'OFF', tone: 'danger' }] };
const GIMBALS: Setting = { kind: 'readout', signal: 'control.weapons.gimbals', label: 'Gimbals', map: { FREE: 'Free', LOCKED: 'Locked' } };
const GUN_STATE: readonly Setting[] = [
  WEAPONS,
  GIMBALS,
  { kind: 'readout', signal: 'control.weapons.pip_lag', label: 'Pip', map: { LEAD: 'Lead', LAG: 'Lag' } },
  { kind: 'readout', signal: 'control.weapons.stagger', label: 'Stagger', map: { ON: 'On', OFF: 'Off' } },
];
/** The four settings in `columns`, inside `at` (its sides divide evenly). */
function gunState([x, y, w, h]: Rect, columns: number): Element[] {
  const cw = w / columns;
  const ch = h / Math.ceil(GUN_STATE.length / columns);
  return GUN_STATE.map((g, i) => ({ at: [x + (i % columns) * cw, y + Math.floor(i / columns) * ch, cw, ch], ...g }));
}

type Key = Omit<ButtonEl, 'at' | 'kind'>;
/** Shields and weapons switch on only: a hand brushing the screen in a fight never drops them. */
const PILOT_KEYS: readonly Key[] = [
  { action: 'v_set_guns_mode', icon: 'crosshair' },
  { action: 'v_weapon_gimbals_state_toggle', icon: 'locate-fixed' },
  { action: 'v_master_mode_set_scm', icon: 'swords' },
  { action: 'v_power_set_shields_on', label: 'Shields on', icon: 'shield-check' },
  { action: 'v_power_set_weapons_on', label: 'Weapons on', icon: 'zap' },
  { action: 'v_weapon_staggered_fire_toggle', label: 'Stagger', icon: 'sparkles' },
];
const GUNNER_KEYS: readonly Key[] = [
  { action: 'v_set_guns_mode', icon: 'crosshair' },
  { action: 'v_weapon_gimbals_state_toggle', icon: 'locate-fixed' },
  { action: 'v_invoke_ping', icon: 'radio' },
  { action: 'v_set_scan_mode', icon: 'scan-search' },
];
/** The keys in 2 or 3 columns, row by row. */
const grid = (list: readonly Key[], columns: 2 | 3): ButtonEl[] => {
  const [w, h] = [24 / columns, (24 * columns) / list.length];
  return list.map((k, i) => ({ kind: 'button', at: [(i % columns) * w, Math.floor(i / columns) * h, w, h], ...k }));
};
/** One key under the other, sharing the height. */
const stacked = (list: readonly Key[]): ButtonEl[] => list.map((k, i) => ({ kind: 'button', at: [0, i * (24 / list.length), 24, 24 / list.length], ...k }));
/** The keys side by side, sharing the width. */
const row = (list: readonly Key[]): ButtonEl[] => list.map((k, i) => ({ kind: 'button', at: [i * (24 / list.length), 0, 24 / list.length, 24], ...k }));

export default panels({
  id: 'combat',
  label: 'Combat',
  order: 40,
  panels: {
    'builtin-threats': {
      name: 'Threats',
      title: 'Threats',
      size: { default: [12, 4], min: [8, 2], max: [24, 7] },
      needs: inShip,
      elements: [threat],
    },
    'builtin-threats-ship': {
      name: 'Threats, or the ship',
      title: 'Threats',
      size: { default: [12, 6], min: [10, 4], max: [24, 12] },
      needs: inShip,
      elements: threatsOver(
        [{ ...ship, at: [0, 0, 11, 24] }, total([12, 0, 12, 9], 'xl', 'start', 'Shields'), { ...hull, at: [12, 9, 12, 9] }, { ...LOCK, at: [12, 18, 12, 6] }],
        [0, 0, 24, 14],
        [total([0, 15, 12, 9], 'xl', 'start', 'Shields'), { ...hull, at: [12, 15, 12, 9] }],
      ),
      shapes: {
        strip: {
          elements: threatsOver(
            [{ ...ship, at: [0, 0, 6, 24] }, total([6, 0, 7, 24], 'xl', 'start', 'Shields'), { ...hull, at: [13, 0, 7, 24] }, { ...LOCK, label: 'Lock', at: [20, 0, 4, 24] }],
            [0, 0, 11, 24],
            [total([11, 0, 7, 24], 'xl', 'start', 'Shields'), { ...hull, at: [18, 0, 6, 24] }],
          ),
        },
        tall: THREATS_DOWN,
        column: THREATS_DOWN,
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
      name: 'Shields and hull, large',
      title: 'Shields and hull',
      size: { default: [10, 7], min: [10, 5], max: [24, 12] },
      needs: inShip,
      elements: [{ ...ship, at: [0, 0, 13, 24] }, total([13, 0, 11, 12], 'xl', 'start', 'Shields'), { ...hull, at: [13, 12, 11, 12] }],
      shapes: {
        strip: { elements: [{ ...ship, at: [0, 0, 12, 24] }, total([13, 0, 11, 12], 'xl', 'start', 'Shields'), { ...hull, at: [13, 12, 11, 12] }] },
        desk: { elements: [{ ...ship, at: [0, 0, 24, 17] }, total([1, 17, 12, 7], 'xl', 'start', 'Shields'), { ...hull, at: [13, 17, 11, 7] }] },
        // The figures one over the other: side by side their xl type outgrew half the width at 10x5.
        tall: { elements: [{ ...ship, at: [0, 0, 24, 14] }, total([1, 14, 23, 5], 'xl', 'start', 'Shields'), { ...hull, at: [1, 19, 23, 5] }] },
        column: { elements: [{ ...ship, at: [0, 0, 24, 13] }, total([1, 13, 23, 5], 'xl', 'start', 'Shields'), { ...hull, at: [1, 18, 23, 6] }] },
      },
    },
    'builtin-defence': {
      name: 'Defence',
      title: 'Defence',
      size: { default: [12, 6], min: [10, 4], max: [24, 12] },
      needs: inShip,
      elements: [{ ...ship, at: [0, 0, 11, 24] }, total([12, 0, 6, 12], 'l', 'start', 'Shields'), { ...hull, size: 'l', at: [12, 12, 6, 12] }, counters([18, 0, 6, 24], [18, 0, 6, 12], [18, 12, 6, 12])],
      shapes: {
        desk: { elements: [{ ...ship, at: [0, 0, 14, 24] }, total([14, 0, 10, 6], 'l', 'start', 'Shields'), { ...hull, size: 'l', at: [14, 6, 10, 6] }, counters([14, 12, 10, 12], [14, 12, 10, 6], [14, 18, 10, 6])] },
        tall: { elements: [{ ...ship, at: [0, 0, 24, 12] }, total([1, 12, 12, 6], 'l', 'start', 'Shields'), { ...hull, size: 'l', at: [13, 12, 11, 6] }, counters([1, 18, 23, 6], [1, 18, 12, 6], [13, 18, 11, 6])] },
        column: { elements: [{ ...ship, at: [0, 0, 24, 9] }, total([1, 9, 23, 4], 'l', 'start', 'Shields'), { ...hull, size: 'l', at: [1, 13, 23, 4] }, counters([1, 17, 23, 7], [1, 17, 23, 3], [1, 20, 23, 4])] },
      },
    },
    'builtin-guns': {
      name: 'Guns',
      title: 'Guns',
      size: { default: [10, 4], min: [8, 3], max: [16, 5] },
      needs: gunSeat,
      elements: [gunsReady([0, 0, 24, 14], [0, 0, 14, 14], [14, 0, 10, 14]), ...gunState([0, 14, 24, 10], 4)],
      shapes: {
        strip: { elements: [gunsReady([0, 0, 11, 24], [0, 0, 6, 24], [6, 0, 5, 24]), { ...WEAPONS, at: [11, 0, 7, 24] }, { ...GIMBALS, at: [18, 0, 6, 24] }] },
        wide: { elements: [gunsReady([0, 0, 12, 24], [0, 0, 6, 24], [6, 0, 6, 24]), ...gunState([12, 0, 12, 24], 2)] },
        desk: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 14, 12], [14, 0, 10, 12]), ...gunState([0, 12, 24, 12], 2)] },
        tall: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 24, 7], [0, 7, 24, 5]), ...gunState([0, 12, 24, 12], 1)] },
        column: { elements: [gunsReady([0, 0, 24, 12], [0, 0, 24, 7], [0, 7, 24, 5]), ...gunState([0, 12, 24, 12], 1)] },
      },
    },
    'builtin-gun-list': {
      name: 'Guns by name',
      title: 'Guns by name',
      size: { default: [10, 4], min: [7, 2], max: [24, 8] },
      needs: gunSeat,
      elements: [{ kind: 'guns', at: [0, 0, 24, 24] }],
    },
    'builtin-gun-rack': {
      name: 'Guns by name, large',
      title: 'Guns',
      size: { default: [12, 6], min: [10, 4], max: [24, 12] },
      needs: gunSeat,
      elements: [gunCount([0, 0, 24, 5], 'bar'), gunNames([0, 6, 24, 18])],
      shapes: {
        strip: { elements: [gunCount([0, 0, 6, 24], 'ring'), gunNames([7, 0, 17, 24])] },
        wide: { elements: [gunCount([0, 0, 7, 24], 'ring'), gunNames([8, 0, 16, 24])] },
      },
    },
    'builtin-countermeasures': {
      name: 'Countermeasures',
      title: 'Countermeasures',
      size: { default: [6, 3], min: [6, 2], max: [12, 4] },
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
      needs: pilotSeat,
      elements: grid(PILOT_KEYS, 2),
      // A place a little taller than wide (the key column of an MFD page): two across, so six keys are squares and not strips.
      shapes: { strip: { elements: grid(PILOT_KEYS, 3) }, wide: { elements: grid(PILOT_KEYS, 3) }, tall: { elements: grid(PILOT_KEYS, 2) }, column: { elements: stacked(PILOT_KEYS) } },
    },
    'builtin-gunner-actions': {
      name: 'Gunner actions',
      title: 'Actions',
      size: { default: [12, 5], min: [12, 4], max: [24, 6] },
      needs: gunSeat,
      elements: grid(GUNNER_KEYS, 2),
      shapes: { strip: { elements: row(GUNNER_KEYS) }, wide: { elements: grid(GUNNER_KEYS, 2) }, tall: { elements: stacked(GUNNER_KEYS) }, column: { elements: stacked(GUNNER_KEYS) } },
    },
  },
});
