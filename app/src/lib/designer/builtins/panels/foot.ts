/**
 * Built-in panels: on foot (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). The worked
 * example of a group: each panel answers one question, in a compact and, where there is more to
 * say, a large version; `size` marks the value the panel is about; `shapes` rearranges it where
 * the default would squeeze. Read-only data; one author at a time owns this file.
 */
import type { BarEl, GaugeEl, LampsEl, ReadoutEl } from '../../panel.ts';
import { panels } from '../_panels.ts';

// The limits of the alert rules for the body (alerts.default.json), so a colour and an alert agree.
const LOW: GaugeEl['tones'] = [{ below: 0.25, tone: 'danger' }, { below: 0.5, tone: 'warn' }];
const HUNGRY: BarEl['tones'] = [{ below: 0.1, tone: 'danger' }, { below: 0.25, tone: 'warn' }];

const pulse = { kind: 'readout', signal: 'actor.heart_rate', label: 'Pulse', icon: 'heart', format: 'int', tones: [{ above: 159, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const body = { kind: 'readout', signal: 'actor.body_temperature', label: 'Body', format: '1dp', tones: [{ below: 35, tone: 'warn' }, { above: 39, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const health = { kind: 'gauge', signal: 'actor.health', label: 'Health', sweep: 270, tones: LOW } satisfies Omit<GaugeEl, 'at'>;
const oxygen = { kind: 'gauge', signal: 'actor.oxygen', label: 'Oxygen', sweep: 270, tones: LOW } satisfies Omit<GaugeEl, 'at'>;
const food = { kind: 'bar', signal: 'actor.food', label: 'Food', tones: HUNGRY } satisfies Omit<BarEl, 'at'>;
const drink = { kind: 'bar', signal: 'actor.drink', label: 'Drink', tones: HUNGRY } satisfies Omit<BarEl, 'at'>;

const air = { kind: 'readout', signal: 'actor.environment.breathable', label: 'Air', map: { true: 'Breathable', false: 'No air' }, tones: [{ is: false, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const outside = { kind: 'readout', signal: 'actor.environment.temperature', label: 'Outside', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
const radiation = { kind: 'readout', signal: 'actor.environment.radiation', label: 'Radiation', format: '1dp', tones: [{ above: 0.29, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const gravity = { kind: 'readout', signal: 'actor.gravity', label: 'Gravity', format: '1dp' } satisfies Omit<ReadoutEl, 'at'>;

const zone = { kind: 'readout', signal: 'game.armistice', label: 'Zone', map: { true: 'Armistice', false: 'Weapons free' }, tones: [{ is: true, tone: 'ok' }] } satisfies Omit<ReadoutEl, 'at'>;
const crime = { kind: 'readout', signal: 'game.crime_stat', label: 'Crime', format: 'int', tones: [{ above: 0, tone: 'danger' }] } satisfies Omit<ReadoutEl, 'at'>;
const you = { kind: 'readout', signal: 'game.mode', label: 'You are', map: { offline: 'Offline', loading: 'Loading', menu: 'In the menu', onfoot: 'On foot', eva: 'EVA', pilot: 'Pilot', gunner: 'Gunner', crew: 'Crew' } } satisfies Omit<ReadoutEl, 'at'>;

const WARNINGS: LampsEl['items'] = [
  { signal: 'alert.health_low', label: 'Health', icon: 'heart' },
  { signal: 'alert.oxygen_low', label: 'Oxygen', icon: 'life-buoy' },
  { signal: 'alert.unbreathable', label: 'Air' },
  { signal: 'alert.radiation', label: 'Radiation' },
  { signal: 'alert.body_cold', label: 'Cold' },
  { signal: 'alert.body_hot', label: 'Heat' },
  { signal: 'alert.hunger_low', label: 'Hunger' },
  { signal: 'alert.thirst_low', label: 'Thirst', icon: 'droplets' },
];

/** In the words every other light here uses. */
const WARNED: LampsEl['items'] = WARNINGS.map((w) => ({ ...w, map: { active: 'Active', clear: 'Clear' } }));

export default panels({
  id: 'foot',
  label: 'On foot',
  order: 10,
  panels: {
    'builtin-vitals': {
      name: 'Vitals',
      title: 'Vitals',
      size: { default: [8, 4], min: [8, 3], max: [16, 8] },
      elements: [
        { ...health, at: [0, 0, 8, 24] },
        { ...oxygen, at: [8, 0, 8, 24] },
        { ...pulse, size: 'l', at: [17, 1, 7, 12] },
        { ...body, at: [17, 14, 7, 9] },
      ],
      shapes: {
        tall: {
          elements: [
            { ...health, at: [0, 0, 12, 12] },
            { ...oxygen, at: [12, 0, 12, 12] },
            { ...pulse, size: 'l', at: [1, 13, 22, 6] },
            { ...body, at: [1, 19, 22, 5] },
          ],
        },
        column: {
          elements: [
            { ...health, at: [0, 0, 24, 8] },
            { ...oxygen, at: [0, 8, 24, 8] },
            { ...pulse, size: 'l', at: [2, 16, 20, 4] },
            { ...body, at: [2, 20, 20, 4] },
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
        tall: {
          elements: [
            { ...health, size: 'l', at: [0, 0, 12, 10] },
            { ...oxygen, size: 'l', at: [12, 0, 12, 10] },
            { ...pulse, size: 'xl', at: [1, 10, 13, 7] },
            { ...body, size: 'l', at: [15, 11, 9, 5] },
            { ...food, at: [1, 18, 22, 3] },
            { ...drink, at: [1, 21, 22, 3] },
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
    'builtin-body-warnings': {
      name: 'Body warnings',
      title: 'Warnings',
      size: { default: [10, 3], min: [9, 3], max: [24, 6] },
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
      size: { default: [6, 3], min: [5, 2], max: [14, 6] },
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
    'builtin-air': {
      name: 'Air around you',
      title: 'Surroundings',
      size: { default: [7, 4], min: [7, 3], max: [12, 6] },
      elements: [
        { ...air, size: 'l', at: [0, 0, 24, 12] },
        { ...outside, at: [0, 13, 8, 11] },
        { ...radiation, at: [8, 13, 8, 11] },
        { ...gravity, at: [16, 13, 8, 11] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...air, size: 'l', at: [0, 0, 7, 24] },
            { ...outside, size: 'l', at: [7, 0, 6, 24] },
            { ...radiation, at: [13, 0, 6, 24] },
            { ...gravity, at: [19, 0, 5, 24] },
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
      size: { default: [7, 3], min: [6, 3], max: [12, 5] },
      elements: [
        { ...zone, size: 'l', at: [0, 0, 24, 12] },
        { ...crime, at: [0, 12, 12, 12] },
        { ...you, at: [12, 12, 12, 12] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...zone, size: 'l', at: [0, 0, 11, 24] },
            { ...crime, size: 'l', at: [11, 0, 6, 24] },
            { ...you, at: [17, 0, 7, 24] },
          ],
        },
        tall: {
          elements: [
            { ...zone, size: 'l', at: [0, 0, 24, 9] },
            { ...crime, size: 'l', at: [0, 9, 24, 8] },
            { ...you, at: [0, 17, 24, 7] },
          ],
        },
        column: {
          elements: [
            { ...zone, size: 'l', at: [0, 0, 24, 8] },
            { ...crime, size: 'l', at: [0, 8, 24, 8] },
            { ...you, size: 'l', at: [0, 16, 24, 8] },
          ],
        },
      },
    },
    'builtin-foot-actions': {
      name: 'On foot actions',
      title: 'Actions',
      size: { default: [10, 5], min: [10, 3], max: [24, 6] },
      elements: [
        { kind: 'button', at: [0, 0, 12, 12], action: 'mobiglas', label: 'mobiGlas', icon: 'radio' },
        { kind: 'button', at: [12, 0, 12, 12], action: 'v_starmap', label: 'Starmap', icon: 'map' },
        { kind: 'button', at: [0, 12, 8, 12], action: 'pc_pit_inventory', label: 'Inventory', icon: 'package' },
        { kind: 'button', at: [8, 12, 8, 12], action: 'toggle_flashlight', label: 'Flashlight', icon: 'flashlight' },
        { kind: 'button', at: [16, 12, 8, 12], action: 'visor_wipe', label: 'Visor wipe', icon: 'droplets' },
      ],
      shapes: {
        strip: {
          elements: [
            { kind: 'button', at: [0, 0, 5, 24], action: 'mobiglas', label: 'mobiGlas', icon: 'radio' },
            { kind: 'button', at: [5, 0, 4, 24], action: 'v_starmap', label: 'Starmap', icon: 'map' },
            { kind: 'button', at: [9, 0, 5, 24], action: 'pc_pit_inventory', label: 'Inventory', icon: 'package' },
            { kind: 'button', at: [14, 0, 5, 24], action: 'toggle_flashlight', label: 'Flashlight', icon: 'flashlight' },
            { kind: 'button', at: [19, 0, 5, 24], action: 'visor_wipe', label: 'Visor wipe', icon: 'droplets' },
          ],
        },
        column: {
          elements: [
            { kind: 'button', at: [0, 0, 24, 5], action: 'mobiglas', label: 'mobiGlas', icon: 'radio' },
            { kind: 'button', at: [0, 5, 24, 5], action: 'v_starmap', label: 'Starmap', icon: 'map' },
            { kind: 'button', at: [0, 10, 24, 5], action: 'pc_pit_inventory', label: 'Inventory', icon: 'package' },
            { kind: 'button', at: [0, 15, 24, 5], action: 'toggle_flashlight', label: 'Flashlight', icon: 'flashlight' },
            { kind: 'button', at: [0, 20, 24, 4], action: 'visor_wipe', label: 'Visor wipe', icon: 'droplets' },
          ],
        },
      },
    },
    'builtin-emotes': {
      name: 'Emotes',
      title: 'Emotes',
      size: { default: [10, 4], min: [9, 3], max: [24, 6] },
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
      },
    },
  },
});
