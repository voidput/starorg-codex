/**
 * Built-in panels: on foot (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). The worked
 * example of a group: each panel answers one question, in a compact and, where there is more to
 * say, a large version; `size` marks the value the panel is about; `shapes` rearranges it where
 * the default would squeeze. Read-only data; one author at a time owns this file.
 */
import type { BannerEl, BannerItem, BarEl, BodyEl, ButtonEl, Element, GaugeEl, IconName, LampItem, LampsEl, ReadoutEl, Rect, StackEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { onFoot, panels } from '../_panels.ts';

/**
 * The limits of the alert rules for the body (alerts.default.json), so a colour and an alert agree:
 * health_low at or below 30 %, health_half 50 %, oxygen_low 25 %, hunger/thirst 25 % and 10 %, body
 * 35/34 and 39/40 degrees, heart_rate_high (a warning) from 160. The rules say "at or below" and a
 * tone says "below"; levels move in steps of 0.01 (temperature 0.1), so a limit sits one step (half
 * a step for the temperature) beyond the rule's.
 */
const HEALTH: GaugeEl['tones'] = [{ below: 0.31, tone: 'danger' }, { below: 0.51, tone: 'warn' }];
const AIR: GaugeEl['tones'] = [{ below: 0.26, tone: 'danger' }];
const HUNGRY: BarEl['tones'] = [{ below: 0.11, tone: 'danger' }, { below: 0.26, tone: 'warn' }];

const pulse = { kind: 'readout', signal: 'actor.heart_rate', label: 'Pulse', icon: 'heart', format: 'int', tones: [{ below: 40, tone: 'danger' }, { above: 159, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const body = { kind: 'readout', signal: 'actor.body_temperature', label: 'Body', format: '1dp', tones: [{ below: 34.05, tone: 'danger' }, { below: 35.05, tone: 'warn' }, { above: 39.95, tone: 'danger' }, { above: 38.95, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const health = { kind: 'gauge', signal: 'actor.health', label: 'Health', sweep: 270, tones: HEALTH } satisfies Omit<GaugeEl, 'at'>;
const oxygen = { kind: 'gauge', signal: 'actor.oxygen', label: 'Oxygen', sweep: 270, tones: AIR } satisfies Omit<GaugeEl, 'at'>;
const food = { kind: 'bar', signal: 'actor.food', label: 'Food', tones: HUNGRY } satisfies Omit<BarEl, 'at'>;
const drink = { kind: 'bar', signal: 'actor.drink', label: 'Drink', tones: HUNGRY } satisfies Omit<BarEl, 'at'>;
/**
 * Food and water, small, the name beside the percent ("FOOD 82%"): a readout in a short row puts
 * its label beside the value. A dash when the game has not said; the colour and its word only at
 * the alert rules' limits (HUNGRY).
 */
const smallFood = { kind: 'readout', signal: 'actor.food', label: 'Food', format: 'percent', tones: HUNGRY } satisfies Omit<ReadoutEl, 'at'>;
const smallWater = { kind: 'readout', signal: 'actor.drink', label: 'Water', format: 'percent', tones: HUNGRY } satisfies Omit<ReadoutEl, 'at'>;
const foodAndWater = (food: Rect, water: Rect): ReadoutEl[] => [
  { ...smallFood, at: food },
  { ...smallWater, at: water },
];

/**
 * Injuries from Game.log's HUD notices (worst first, "TORSO T1 · L ARM T3"), only while there is
 * one: the worst severity as a word with its tone (danger severe, warn moderate), then the parts.
 * Without one the gauges keep their whole height. Not every game build writes the notice.
 */
const INJURED: Rule = { signal: 'game.log.injuries.count', above: 0 };
const injuryWorst = {
  kind: 'readout',
  signal: 'game.log.injuries.worst',
  label: 'Injury',
  map: { severe: 'Severe', moderate: 'Moderate', other: 'Injured', minor: 'Minor', none: 'None' },
  tones: [{ is: 'severe', tone: 'danger' }, { is: 'moderate', tone: 'warn' }, { is: 'other', tone: 'warn' }],
} satisfies Omit<ReadoutEl, 'at'>;
const injuryParts = { kind: 'readout', signal: 'game.log.injuries', label: 'Parts' } satisfies Omit<ReadoutEl, 'at'>;
/** `whole`: the gauges as they are; `short`: the gauges above the injury line, `worst` and `parts` its two halves. */
const withInjuries = (at: Rect, whole: Element[], short: Element[], worst: Rect, parts: Rect): StackEl => ({
  kind: 'stack',
  at,
  cases: [{ when: INJURED, elements: [...short, { ...injuryWorst, at: worst }, { ...injuryParts, at: parts }] }],
  else: whole,
});

/**
 * The body as a figure (`body` element, lib/designer/body.ts): each part Game.log last reported
 * injured, filled in its tone with its tier. Beside it health and oxygen, and the worst alert about
 * the body by name with what to do, in the words of the warning line (_panels.ts): the critical
 * ones first, then the warnings. Nothing about armour, the suit or a weapon: no signal says any.
 */
const bodyAlert = (ids: string[], text: string, tone: 'warn' | 'danger'): BannerItem => ({ when: ids.length === 1 ? { signal: `alert.${ids[0]}`, is: true } : { any: ids.map((id) => ({ signal: `alert.${id}`, is: true })) }, text, tone });
/** Seven critical ones and a banner holds six: two groups, in the warning line's order. */
const BODY_CRITICAL: BannerItem[] = [
  bodyAlert(['oxygen_low'], 'Oxygen low: get to air', 'danger'),
  bodyAlert(['health_low'], 'Health low: heal now', 'danger'),
  bodyAlert(['radiation_critical'], 'Radiation critical: leave now', 'danger'),
  bodyAlert(['thirst_critical'], 'Dehydrated: drink now', 'danger'),
  bodyAlert(['hunger_critical'], 'Starving: eat now', 'danger'),
];
const BODY_TEMPERATURE: BannerItem[] = [
  bodyAlert(['body_cold_critical'], 'Freezing: get to shelter', 'danger'),
  bodyAlert(['body_hot_critical'], 'Overheating: get to shelter', 'danger'),
];
const BODY_WARNING: BannerItem[] = [
  bodyAlert(['unbreathable'], 'No air here: helmet on', 'warn'),
  bodyAlert(['health_half'], 'Health at half: heal up', 'warn'),
  bodyAlert(['radiation'], 'Radiation: move away', 'warn'),
  bodyAlert(['body_cold', 'body_hot'], 'Suit temperature: find shelter', 'warn'),
  bodyAlert(['thirst_low'], 'Thirsty: drink soon', 'warn'),
  bodyAlert(['hunger_low'], 'Hungry: eat soon', 'warn'),
];
const BODY_CALM = 'No body alert';
const worstBodyAlert = (at: Rect): StackEl => {
  const banner = (items: BannerItem[]): BannerEl => ({ kind: 'banner', at, items, calm: BODY_CALM });
  return {
    kind: 'stack',
    at,
    cases: [BODY_CRITICAL, BODY_TEMPERATURE].map((items) => ({ when: { any: items.map((i) => i.when) }, elements: [banner(items)] })),
    else: [banner(BODY_WARNING)],
  };
};
const figure = (at: Rect): BodyEl => ({ kind: 'body', at });

const air = { kind: 'readout', signal: 'actor.environment.breathable', label: 'Air', map: { true: 'Good', false: 'None' }, tones: [{ is: false, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const outside = { kind: 'readout', signal: 'actor.environment.temperature', label: 'Outside', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
const radiation = { kind: 'readout', signal: 'actor.environment.radiation', label: 'Radiation', format: '1dp', tones: [{ above: 0.29, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const gravity = { kind: 'readout', signal: 'actor.gravity', label: 'Gravity', format: '1dp' } satisfies Omit<ReadoutEl, 'at'>;

const zone = { kind: 'readout', signal: 'game.armistice', label: 'Zone', map: { true: 'Armistice', false: 'No armistice' } } satisfies Omit<ReadoutEl, 'at'>;
const crime = { kind: 'readout', signal: 'game.crime_stat', label: 'CrimeStat', format: 'int', tones: [{ above: 0, tone: 'danger' }] } satisfies Omit<ReadoutEl, 'at'>;

/** Each says how: low, high or critical. The air is the surroundings' own answer, not a second one here. */
const warned = (signal: string, label: string, active: string, icon?: IconName): LampItem => ({ signal, label, ...(icon ? { icon } : {}), map: { active, clear: 'OK' } });
const WARNED: LampsEl['items'] = [
  warned('alert.health_low', 'Health', 'Low', 'heart'),
  warned('alert.oxygen_low', 'Oxygen', 'Low', 'life-buoy'),
  warned('alert.body_cold', 'Body cold', 'Low'),
  warned('alert.body_hot', 'Body heat', 'High'),
  warned('alert.radiation', 'Radiation', 'High'),
  warned('alert.radiation_critical', 'Dose', 'Critical'),
  warned('alert.hunger_low', 'Food', 'Low'),
  warned('alert.thirst_low', 'Drink', 'Low', 'droplets'),
];

/** The everyday ones, in one order on every shape. */
const ACTIONS: readonly [string, string][] = [
  ['mobiglas', 'mobiGlas'],
  ['v_starmap', 'Starmap'],
  ['toggleEquipHelmet', 'Helmet'],
  ['toggle_flashlight', 'Flashlight'],
  ['visor_wipe', 'Visor wipe'],
  ['pc_pit_inventory', 'Inventory'],
];
const keys = (columns: 1 | 2 | 3): ButtonEl[] => {
  const [w, h] = [24 / columns, (24 * columns) / ACTIONS.length];
  return ACTIONS.map(([action, label], i) => ({ kind: 'button', at: [(i % columns) * w, Math.floor(i / columns) * h, w, h], action, label }));
};

/**
 * Signals to the squad, large, for a fight on foot: the emotes the game lists that say something to
 * the others, by the emote's own name. The game lists no forward, left, right or stop signal
 * (mock-actions.ts), so there is no arrow and no claim that one of these is one. Wait sits in the
 * middle; Point, the one that says "there", on top.
 */
const sign = (action: string, label: string, icon: IconName) => (at: Rect): ButtonEl => ({ kind: 'button', at, action, label, icon });
const point = sign('emote_point', 'Point', 'navigation');
const come = sign('emote_come', 'Come', 'users');
const hold = sign('emote_wait', 'Wait', 'hand');
const agree = sign('emote_agree', 'Agree', 'circle-check');
const disagree = sign('emote_disagree', 'Disagree', 'circle-x');
/** Point across the top, Come and Wait under it, Agree and Disagree at the bottom. */
const SIGNALS_STACKED: ButtonEl[] = [point([0, 0, 24, 8]), come([0, 8, 12, 8]), hold([12, 8, 12, 8]), agree([0, 16, 12, 8]), disagree([12, 16, 12, 8])];
/** A low wide tile: two rows, Point first, Wait in the middle of the top; three rows would leave each under 44 px high. */
const SIGNALS_WIDE: ButtonEl[] = [point([0, 0, 8, 12]), hold([8, 0, 8, 12]), come([16, 0, 8, 12]), agree([0, 12, 12, 12]), disagree([12, 12, 12, 12])];
/** One row, Wait in the middle; the longest name the widest key, so a phone keeps it whole at 11 px. */
const SIGNALS_ROW: ButtonEl[] = [come([0, 0, 5, 24]), point([5, 0, 4, 24]), hold([9, 0, 4, 24]), agree([13, 0, 5, 24]), disagree([18, 0, 6, 24])];
/** One above the other, Point first, Wait in the middle. */
const SIGNALS_COLUMN: ButtonEl[] = [point([0, 0, 24, 5]), come([0, 5, 24, 5]), hold([0, 10, 24, 4]), agree([0, 14, 24, 5]), disagree([0, 19, 24, 5])];

/** You and what is around you in one row, for a touch strip: the figures of Vitals and Air around you. */
const smallHealth = { kind: 'readout', signal: 'actor.health', label: 'Health', format: 'percent', tones: HEALTH } satisfies Omit<ReadoutEl, 'at'>;
const smallOxygen = { kind: 'readout', signal: 'actor.oxygen', label: 'Oxygen', format: 'percent', tones: AIR } satisfies Omit<ReadoutEl, 'at'>;
const FOOT_LINE_DOWN: { elements: Element[] } = {
  elements: [
    { ...smallHealth, size: 'l', at: [0, 0, 12, 8] },
    { ...smallOxygen, size: 'l', at: [12, 0, 12, 8] },
    { ...body, size: 'l', at: [0, 8, 12, 8] },
    { ...air, size: 'l', at: [12, 8, 12, 8] },
    { ...outside, size: 'l', at: [0, 16, 12, 8] },
    { ...radiation, size: 'l', at: [12, 16, 12, 8] },
  ],
};

export default panels({
  id: 'foot',
  label: 'On foot',
  order: 10,
  panels: {
    'builtin-vitals': {
      name: 'Vitals',
      title: 'Vitals',
      size: { default: [9, 5], min: [9, 5], max: [16, 8] },
      elements: [
        withInjuries(
          [0, 0, 16, 24],
          [
            { ...health, at: [0, 0, 8, 24] },
            { ...oxygen, at: [8, 0, 8, 24] },
          ],
          [
            { ...health, at: [0, 0, 8, 18] },
            { ...oxygen, at: [8, 0, 8, 18] },
          ],
          // Parts, the longer of the two, the wider; six rows keep both names at 11 px on a tablet.
          [0, 18, 4, 6],
          [4, 18, 12, 6],
        ),
        { ...pulse, size: 'l', at: [17, 0, 7, 9] },
        { ...body, at: [17, 9, 7, 7] },
        ...foodAndWater([17, 16, 7, 4], [17, 20, 7, 4]),
      ],
      shapes: {
        // Near square (its usual size on a tablet or a phone lying down): the gauges side by side over
        // the figures, the injury line under them, so no name has a seventh of the width.
        desk: {
          elements: [
            withInjuries(
              [0, 0, 24, 17],
              [
                { ...health, at: [0, 0, 12, 17] },
                { ...oxygen, at: [12, 0, 12, 17] },
              ],
              // A gauge's name is 12 % of its box: half the rows keep it whole.
              [
                { ...health, at: [0, 0, 12, 12] },
                { ...oxygen, at: [12, 0, 12, 12] },
              ],
              [0, 12, 7, 5],
              [7, 12, 17, 5],
            ),
            { ...pulse, at: [0, 17, 6, 7] },
            { ...body, at: [6, 17, 6, 7] },
            ...foodAndWater([12, 17, 6, 7], [18, 17, 6, 7]),
          ],
        },
        tall: {
          elements: [
            // The injury line three rows high: in two its names stood over figures with no room.
            withInjuries(
              [0, 0, 24, 13],
              [
                { ...health, at: [0, 0, 12, 13] },
                { ...oxygen, at: [12, 0, 12, 13] },
              ],
              [
                { ...health, at: [0, 0, 12, 10] },
                { ...oxygen, at: [12, 0, 12, 10] },
              ],
              [1, 10, 7, 3],
              [8, 10, 15, 3],
            ),
            { ...pulse, size: 'l', at: [1, 13, 22, 4] },
            { ...body, at: [1, 17, 22, 3] },
            ...foodAndWater([1, 20, 22, 2], [1, 22, 22, 2]),
          ],
        },
        column: {
          elements: [
            withInjuries(
              [0, 0, 24, 16],
              [
                { ...health, at: [0, 0, 24, 8] },
                { ...oxygen, at: [0, 8, 24, 8] },
              ],
              // The injury line in two rows: the parts' names side by side with Injury fell to 8 px.
              [
                { ...health, at: [0, 0, 24, 6] },
                { ...oxygen, at: [0, 6, 24, 6] },
              ],
              [2, 12, 20, 2],
              [2, 14, 20, 2],
            ),
            { ...pulse, size: 'l', at: [2, 16, 20, 3] },
            { ...body, at: [2, 19, 20, 3] },
            ...foodAndWater([2, 22, 20, 1], [2, 23, 20, 1]),
          ],
        },
      },
    },
    'builtin-vitals-large': {
      name: 'Vitals, large',
      title: 'Vitals',
      size: { default: [14, 8], min: [10, 6], max: [24, 12] },
      elements: [
        { ...health, size: 'l', at: [0, 0, 8, 17] },
        { ...oxygen, size: 'l', at: [8, 0, 8, 17] },
        { ...pulse, size: 'xl', at: [17, 0, 7, 10] },
        { ...body, size: 'l', at: [17, 11, 7, 6] },
        { ...food, at: [0, 18, 11, 6] },
        { ...drink, at: [13, 18, 11, 6] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...health, size: 'l', at: [0, 0, 6, 24] },
            { ...oxygen, size: 'l', at: [6, 0, 6, 24] },
            { ...pulse, size: 'xl', at: [13, 0, 6, 14] },
            { ...body, size: 'l', at: [13, 15, 6, 9] },
            { ...food, at: [19, 2, 5, 9] },
            { ...drink, at: [19, 13, 5, 9] },
          ],
        },
        // Near square (a phone's upright page beside the body): the rings side by side over the rest, as tall.
        desk: {
          elements: [
            { ...health, size: 'l', at: [0, 0, 12, 13] },
            { ...oxygen, size: 'l', at: [12, 0, 12, 13] },
            { ...pulse, size: 'xl', at: [1, 13, 13, 5] },
            { ...body, size: 'l', at: [15, 13, 9, 5] },
            ...foodAndWater([0, 18, 12, 6], [12, 18, 12, 6]),
          ],
        },
        tall: {
          elements: [
            { ...health, size: 'l', at: [0, 0, 12, 12] },
            { ...oxygen, size: 'l', at: [12, 0, 12, 12] },
            { ...pulse, size: 'xl', at: [1, 12, 13, 6] },
            { ...body, size: 'l', at: [15, 12, 9, 6] },
            // Side by side and twice as high as stacked: a bar's name is 30 % of its height at most.
            { ...food, at: [1, 18, 11, 6] },
            { ...drink, at: [13, 18, 11, 6] },
          ],
        },
        column: {
          elements: [
            { ...health, size: 'l', at: [0, 0, 24, 7] },
            { ...oxygen, size: 'l', at: [0, 7, 24, 7] },
            { ...pulse, size: 'xl', at: [2, 14, 20, 4] },
            { ...body, size: 'l', at: [2, 18, 20, 2] },
            { ...food, at: [2, 20, 20, 2] },
            { ...drink, at: [2, 22, 20, 2] },
          ],
        },
      },
    },
    'builtin-body': {
      name: 'Body',
      title: 'Body',
      size: { default: [6, 5], min: [6, 5], max: [16, 10] },
      elements: [figure([0, 0, 9, 24]), { ...health, at: [9, 0, 8, 16] }, { ...oxygen, at: [17, 0, 7, 16] }, worstBodyAlert([9, 16, 15, 8])],
      shapes: {
        strip: { elements: [figure([0, 0, 4, 24]), { ...health, at: [4, 0, 6, 24] }, { ...oxygen, at: [10, 0, 6, 24] }, worstBodyAlert([16, 0, 8, 24])] },
        // The dials as wide as the figure leaves: a ring's name is 12 % of its box, 11 px from a 92 px box
        // (6 columns of an upright tablet leave the dials 16 of 24).
        tall: { elements: [figure([0, 0, 8, 24]), { ...health, at: [8, 0, 16, 10] }, { ...oxygen, at: [8, 10, 16, 10] }, worstBodyAlert([8, 20, 16, 4])] },
        column: {
          elements: [
            figure([0, 0, 24, 13]),
            { kind: 'bar', signal: 'actor.health', label: 'Health', tones: HEALTH, at: [0, 13, 24, 3] },
            { kind: 'bar', signal: 'actor.oxygen', label: 'Oxygen', tones: AIR, at: [0, 16, 24, 3] },
            worstBodyAlert([0, 19, 24, 5]),
          ],
        },
      },
    },
    'builtin-body-figure': {
      name: 'Body figure',
      title: 'Body',
      // Beside large vitals (the On foot design): the figure large and the worst alert, no second
      // health and oxygen.
      size: { default: [4, 8], min: [3, 5], max: [10, 12] },
      elements: [figure([0, 0, 24, 18]), worstBodyAlert([0, 18, 24, 6])],
      shapes: {
        strip: { elements: [figure([0, 0, 10, 24]), worstBodyAlert([10, 0, 14, 24])] },
        wide: { elements: [figure([0, 0, 12, 24]), worstBodyAlert([12, 0, 12, 24])] },
      },
    },
    'builtin-body-warnings': {
      name: 'Body warnings',
      title: 'Warnings',
      size: { default: [11, 4], min: [11, 4], max: [24, 6] },
      elements: [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns: 4, items: WARNED }],
      shapes: {
        desk: { elements: [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns: 2, items: WARNED }] },
        tall: { elements: [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns: 2, items: WARNED }] },
        column: { elements: [{ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns: 1, items: WARNED }] },
      },
    },
    'builtin-food-drink': {
      name: 'Food and drink',
      title: 'Food and drink',
      size: { default: [6, 3], min: [6, 3], max: [14, 6] },
      elements: [
        { ...food, at: [0, 1, 24, 11] },
        { ...drink, at: [0, 13, 24, 11] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...food, at: [0, 4, 11, 16] },
            { ...drink, at: [13, 4, 11, 16] },
          ],
        },
      },
    },
    'builtin-foot-line': {
      name: 'On foot, one row',
      title: 'On foot',
      size: { default: [24, 3], min: [20, 2], max: [24, 4] },
      elements: [
        { ...smallHealth, size: 'l', at: [0, 0, 4, 24] },
        { ...smallOxygen, size: 'l', at: [4, 0, 4, 24] },
        { ...body, size: 'l', at: [8, 0, 4, 24] },
        { ...air, size: 'l', at: [12, 0, 4, 24] },
        { ...outside, size: 'l', at: [16, 0, 4, 24] },
        { ...radiation, size: 'l', at: [20, 0, 4, 24] },
      ],
      shapes: {
        // Two rows of three on a phone's width, where six names in a row have no room.
        wide: {
          elements: [
            { ...smallHealth, size: 'l', at: [0, 0, 8, 12] },
            { ...smallOxygen, size: 'l', at: [8, 0, 8, 12] },
            { ...body, size: 'l', at: [16, 0, 8, 12] },
            { ...air, size: 'l', at: [0, 12, 8, 12] },
            { ...outside, size: 'l', at: [8, 12, 8, 12] },
            { ...radiation, size: 'l', at: [16, 12, 8, 12] },
          ],
        },
        desk: FOOT_LINE_DOWN,
        tall: FOOT_LINE_DOWN,
        column: FOOT_LINE_DOWN,
      },
    },
    'builtin-air': {
      name: 'Air around you',
      title: 'Surroundings',
      size: { default: [8, 4], min: [8, 4], max: [12, 6] },
      elements: [
        { ...air, size: 'l', at: [0, 0, 24, 12] },
        { ...outside, at: [0, 13, 8, 11] },
        { ...radiation, at: [8, 13, 8, 11] },
        { ...gravity, at: [16, 13, 8, 11] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...air, size: 'l', at: [0, 0, 5, 24] },
            { ...outside, size: 'l', at: [5, 0, 6, 24] },
            { ...radiation, at: [11, 0, 7, 24] },
            { ...gravity, at: [18, 0, 6, 24] },
          ],
        },
        // Two by two on a squarer tile: three figures a row leave each a cell narrower than Radiation.
        wide: {
          elements: [
            { ...air, size: 'l', at: [0, 0, 12, 12] },
            { ...outside, at: [12, 0, 12, 12] },
            { ...radiation, at: [0, 12, 12, 12] },
            { ...gravity, at: [12, 12, 12, 12] },
          ],
        },
        tall: {
          elements: [
            { ...air, size: 'l', at: [0, 0, 24, 10] },
            { ...outside, size: 'l', at: [0, 10, 24, 7] },
            { ...radiation, at: [0, 17, 12, 7] },
            { ...gravity, at: [12, 17, 12, 7] },
          ],
        },
        column: {
          elements: [
            { ...air, size: 'l', at: [0, 0, 24, 6] },
            { ...outside, size: 'l', at: [0, 6, 24, 6] },
            { ...radiation, size: 'l', at: [0, 12, 24, 6] },
            { ...gravity, size: 'l', at: [0, 18, 24, 6] },
          ],
        },
      },
    },
    'builtin-zone': {
      name: 'Zone and law',
      title: 'Law',
      size: { default: [8, 3], min: [7, 2], max: [12, 5] },
      // CrimeStat a column wider than it was: in 10 of 24 its name did not fit a narrow tile at 9.5 px.
      elements: [{ ...zone, size: 'l', at: [0, 0, 13, 24] }, { ...crime, size: 'l', at: [13, 0, 11, 24] }],
      shapes: {
        // One over the other short of a strip: side by side, "No armistice" fell to 9 px beside a 43 px 0.
        wide: { elements: [{ ...zone, size: 'l', at: [0, 0, 24, 12] }, { ...crime, size: 'l', at: [0, 12, 24, 12] }] },
        desk: { elements: [{ ...zone, size: 'l', at: [0, 0, 24, 12] }, { ...crime, size: 'l', at: [0, 12, 24, 12] }] },
        tall: { elements: [{ ...zone, size: 'l', at: [0, 0, 24, 12] }, { ...crime, size: 'l', at: [0, 12, 24, 12] }] },
        column: { elements: [{ ...zone, size: 'l', at: [0, 0, 24, 12] }, { ...crime, size: 'l', at: [0, 12, 24, 12] }] },
      },
    },
    'builtin-foot-actions': {
      name: 'On foot actions',
      title: 'Actions',
      size: { default: [12, 5], min: [12, 4], max: [24, 6] },
      elements: keys(3),
      shapes: { tall: { elements: keys(2) }, column: { elements: keys(1) } },
    },
    'builtin-signals': {
      name: 'Signals',
      title: 'Signals',
      needs: onFoot,
      // Eight by three at least: narrower, the row of five has keys under 44 px and Disagree under 11 px.
      size: { default: [8, 4], min: [8, 3], max: [24, 8] },
      elements: SIGNALS_STACKED,
      shapes: { strip: { elements: SIGNALS_ROW }, wide: { elements: SIGNALS_WIDE }, column: { elements: SIGNALS_COLUMN } },
    },
    'builtin-emotes-all': {
      name: 'All emotes',
      title: 'All emotes',
      size: { default: [12, 6], min: [8, 3], max: [24, 12] },
      elements: [{ kind: 'emotes', at: [0, 0, 24, 24] }],
    },
    'builtin-emotes': {
      name: 'Emotes',
      title: 'Emotes',
      size: { default: [12, 4], min: [12, 3], max: [24, 6] },
      elements: [
        { kind: 'button', at: [0, 0, 6, 12], action: 'emote_wave', label: 'Wave' },
        { kind: 'button', at: [6, 0, 6, 12], action: 'emote_salute', label: 'Salute' },
        { kind: 'button', at: [12, 0, 6, 12], action: 'emote_point', label: 'Point' },
        { kind: 'button', at: [18, 0, 6, 12], action: 'emote_come', label: 'Come' },
        { kind: 'button', at: [0, 12, 6, 12], action: 'emote_agree', label: 'Agree' },
        { kind: 'button', at: [6, 12, 6, 12], action: 'emote_disagree', label: 'Disagree' },
        { kind: 'button', at: [12, 12, 6, 12], action: 'emote_wait', label: 'Wait' },
        { kind: 'button', at: [18, 12, 6, 12], action: 'emote_cheer', label: 'Cheer' },
      ],
      shapes: {
        tall: {
          elements: [
            { kind: 'button', at: [0, 0, 12, 6], action: 'emote_wave', label: 'Wave' },
            { kind: 'button', at: [12, 0, 12, 6], action: 'emote_salute', label: 'Salute' },
            { kind: 'button', at: [0, 6, 12, 6], action: 'emote_point', label: 'Point' },
            { kind: 'button', at: [12, 6, 12, 6], action: 'emote_come', label: 'Come' },
            { kind: 'button', at: [0, 12, 12, 6], action: 'emote_agree', label: 'Agree' },
            { kind: 'button', at: [12, 12, 12, 6], action: 'emote_disagree', label: 'Disagree' },
            { kind: 'button', at: [0, 18, 12, 6], action: 'emote_wait', label: 'Wait' },
            { kind: 'button', at: [12, 18, 12, 6], action: 'emote_cheer', label: 'Cheer' },
          ],
        },
        column: {
          elements: [
            { kind: 'button', at: [0, 0, 12, 6], action: 'emote_wave', label: 'Wave' },
            { kind: 'button', at: [12, 0, 12, 6], action: 'emote_salute', label: 'Salute' },
            { kind: 'button', at: [0, 6, 12, 6], action: 'emote_point', label: 'Point' },
            { kind: 'button', at: [12, 6, 12, 6], action: 'emote_come', label: 'Come' },
            { kind: 'button', at: [0, 12, 12, 6], action: 'emote_agree', label: 'Agree' },
            { kind: 'button', at: [12, 12, 12, 6], action: 'emote_disagree', label: 'Disagree' },
            { kind: 'button', at: [0, 18, 12, 6], action: 'emote_wait', label: 'Wait' },
            { kind: 'button', at: [12, 18, 12, 6], action: 'emote_cheer', label: 'Cheer' },
          ],
        },
      },
    },
  },
});
