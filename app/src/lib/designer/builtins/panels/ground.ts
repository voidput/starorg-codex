/**
 * Built-in panels: ground vehicle (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): a
 * wheeled one, a grav-lev bike or a boat. They read the ship signals, which a vehicle fills too;
 * no shields, no quantum drive. Read-only data; one author at a time owns this file.
 */
import type { ButtonEl, GaugeEl, LampsEl, ReadoutEl, TapeEl } from '../../panel.ts';
import { panels } from '../_panels.ts';

const driving = { context: ['ground'], empty: 'No ground vehicle' } satisfies { context: 'ground'[]; empty: string };

const speed = { kind: 'readout', signal: 'ship.speed', label: 'Speed', icon: 'gauge', format: 'int', unit: 'm/s' } satisfies Omit<ReadoutEl, 'at'>;
const load = { kind: 'readout', signal: 'ship.g', label: 'G-load', format: '1dp', tones: [{ above: 8.95, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const heading = { kind: 'tape', signal: 'ship.heading', span: 120, step: 10, size: 'l' } satisfies Omit<TapeEl, 'at'>;
const lights = { kind: 'button', action: 'v_lights', label: 'Lights', icon: 'flashlight', state: 'control.lights' } satisfies Omit<ButtonEl, 'at'>;
const ping = { kind: 'button', action: 'v_invoke_ping', label: 'Radar ping', icon: 'radio' } satisfies Omit<ButtonEl, 'at'>;
const starmap = { kind: 'button', action: 'v_starmap', label: 'Starmap', icon: 'map' } satisfies Omit<ButtonEl, 'at'>;

// The limits of the alert rules for a vehicle (alerts.default.json), so a colour and an alert agree.
const hull = { kind: 'gauge', signal: 'ship.hull', label: 'Hull', sweep: 270, tones: [{ below: 0.25, tone: 'danger' }, { below: 0.5, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;
const fuel = { kind: 'gauge', signal: 'ship.fuel.hydrogen', label: 'Fuel', sweep: 270, tones: [{ below: 0.1, tone: 'danger' }, { below: 0.2, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;
const boost = { kind: 'gauge', signal: 'ship.boost', label: 'Boost', sweep: 270, tones: [{ below: 0.25, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;

const LEVEL = { off: 'Off', nominal: 'OK', minor: 'Minor', major: 'Major', unknown: 'Unknown' };
const LAMPS: LampsEl['items'] = [
  { signal: 'ship.lamp.pwr', label: 'Power', icon: 'zap', map: LEVEL },
  { signal: 'ship.lamp.wpn', label: 'Weapons', icon: 'crosshair', map: LEVEL },
  { signal: 'ship.lamp.thr', label: 'Drive', map: LEVEL },
  { signal: 'ship.lamp.prox', label: 'Proximity', map: { ...LEVEL, off: 'Clear' } },
  { signal: 'ship.lamp.hit', label: 'Hit', map: { ...LEVEL, off: 'Clear' } },
  { signal: 'ship.lamp.misl', label: 'Missile', map: { ...LEVEL, off: 'Clear' } },
];
const lamps = (columns: number): LampsEl => ({ kind: 'lamps', at: [0, 0, 24, 24], size: 'l', columns, items: LAMPS });

export default panels({
  id: 'ground',
  label: 'Ground vehicle',
  order: 70,
  panels: {
    'builtin-drive-large': {
      name: 'Drive, large',
      title: 'Drive',
      size: { default: [12, 8], min: [9, 6], max: [24, 12] },
      needs: driving,
      elements: [
        { ...speed, size: 'xl', at: [0, 0, 16, 11] },
        { ...load, size: 'l', at: [17, 0, 7, 11] },
        { ...heading, at: [0, 12, 24, 5] },
        { ...lights, at: [0, 18, 8, 6] },
        { ...ping, at: [8, 18, 8, 6] },
        { ...starmap, at: [16, 18, 8, 6] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...speed, size: 'xl', at: [0, 0, 8, 24] },
            { ...load, size: 'l', at: [8, 14, 9, 10] },
            { ...heading, at: [8, 0, 9, 13] },
            { ...lights, at: [18, 0, 6, 8] },
            { ...ping, at: [18, 8, 6, 8] },
            { ...starmap, at: [18, 16, 6, 8] },
          ],
        },
        tall: {
          elements: [
            { ...speed, size: 'xl', at: [0, 0, 24, 7] },
            { ...load, size: 'l', at: [0, 7, 24, 4] },
            { ...heading, at: [0, 11, 24, 4] },
            { ...lights, at: [0, 15, 24, 3] },
            { ...ping, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
        column: {
          elements: [
            { ...speed, size: 'xl', at: [0, 0, 24, 7] },
            { ...load, size: 'l', at: [0, 7, 24, 4] },
            { ...heading, at: [0, 11, 24, 4] },
            { ...lights, at: [0, 15, 24, 3] },
            { ...ping, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
      },
    },
    'builtin-vehicle': {
      name: 'Vehicle',
      title: 'Vehicle',
      size: { default: [10, 4], min: [8, 3], max: [20, 8] },
      needs: driving,
      elements: [
        { ...hull, at: [0, 0, 8, 24] },
        { ...fuel, at: [8, 0, 8, 24] },
        { ...boost, at: [16, 0, 8, 24] },
      ],
      shapes: {
        desk: {
          elements: [
            { ...hull, size: 'l', at: [0, 0, 14, 24] },
            { ...fuel, at: [14, 0, 10, 12] },
            { ...boost, at: [14, 12, 10, 12] },
          ],
        },
        tall: {
          elements: [
            { ...hull, size: 'l', at: [0, 0, 24, 14] },
            { ...fuel, at: [0, 14, 12, 10] },
            { ...boost, at: [12, 14, 12, 10] },
          ],
        },
        column: {
          elements: [
            { ...hull, at: [0, 0, 24, 8] },
            { ...fuel, at: [0, 8, 24, 8] },
            { ...boost, at: [0, 16, 24, 8] },
          ],
        },
      },
    },
    'builtin-vehicle-lamps': {
      name: 'Vehicle lamps',
      title: 'Warnings',
      size: { default: [12, 4], min: [9, 3], max: [24, 6] },
      needs: driving,
      elements: [lamps(3)],
      shapes: {
        tall: { elements: [lamps(2)] },
        column: { elements: [lamps(1)] },
      },
    },
  },
});
