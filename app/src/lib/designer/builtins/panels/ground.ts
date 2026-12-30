/**
 * Built-in panels: ground vehicle (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"): a
 * wheeled one, a grav-lev bike or a boat. They read the ship signals, which a vehicle fills too;
 * no shields, no quantum drive. Read-only data; one author at a time owns this file.
 */
import type { ButtonEl, DialEl, GaugeEl, LampsEl, ReadoutEl, Rect, StackEl, TapeEl } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { forSeat, panels } from '../_panels.ts';

const driving = { context: ['ground'], empty: 'No ground vehicle' } satisfies { context: 'ground'[]; empty: string };

/** The same dial as in flight, on a vehicle's scale. */
const wheels = { kind: 'dial', signal: 'ship.speed', label: 'Speed', format: 'int', min: 0, max: 80 } satisfies Omit<DialEl, 'at'>;
/**
 * A grav-lev bike flies on a ship's flight model: SCM 190 to 225 m/s, boost 270 to 305 m/s (Dragonfly
 * and Nox, game data LIVE 5.0), so its scale ends above the fastest boost.
 */
const GRAVLEV: Rule = { signal: 'ship.vehicle_type', is: 'gravlev' };
const speedDial = (at: Rect): StackEl => ({ kind: 'stack', at, cases: [{ when: GRAVLEV, elements: [{ ...wheels, max: 320, at }] }], else: [{ ...wheels, at }] });
const load = { kind: 'readout', signal: 'ship.g', label: 'G now', format: '1dp', tones: [{ above: 8.95, tone: 'danger' }] } satisfies Omit<ReadoutEl, 'at'>;
const heading = { kind: 'tape', signal: 'ship.heading', span: 120, step: 10, size: 'l' } satisfies Omit<TapeEl, 'at'>;
const lights = { kind: 'button', action: 'v_lights', label: 'Lights', icon: 'flashlight', state: 'control.lights' } satisfies Omit<ButtonEl, 'at'>;
const ping = { kind: 'button', action: 'v_invoke_ping', label: 'Radar ping', icon: 'radio' } satisfies Omit<ButtonEl, 'at'>;
const starmap = { kind: 'button', action: 'v_starmap', label: 'Starmap', icon: 'map' } satisfies Omit<ButtonEl, 'at'>;

// The limits of the alert rules for a vehicle (alerts.default.json), so a colour and an alert agree:
// the rules say "at or below", a tone "below", and levels move in steps of 0.01, so one step above.
const hull = { kind: 'gauge', signal: 'ship.hull', label: 'Hull', sweep: 270, tones: [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }], hit: true } satisfies Omit<GaugeEl, 'at'>;
const fuel = { kind: 'gauge', signal: 'ship.fuel.hydrogen', label: 'Fuel', sweep: 270, tones: [{ below: 0.11, tone: 'danger' }, { below: 0.21, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;
const boost = { kind: 'gauge', signal: 'ship.boost', label: 'Boost', sweep: 270, tones: [{ below: 0.26, tone: 'warn' }] } satisfies Omit<GaugeEl, 'at'>;

const LEVEL = { off: 'Off', nominal: 'OK', minor: 'Minor', major: 'Major', unknown: 'Unknown' };
const CLEAR = { ...LEVEL, off: 'Clear', nominal: 'Clear' };
const LAMPS: LampsEl['items'] = [
  { signal: 'ship.lamp.pwr', label: 'Power', icon: 'zap', map: LEVEL },
  { signal: 'ship.lamp.wpn', label: 'Weapons', icon: 'crosshair', map: LEVEL },
  { signal: 'ship.lamp.thr', label: 'Drive', map: LEVEL },
  { signal: 'ship.lamp.prox', label: 'Proximity', map: CLEAR },
  { signal: 'ship.lamp.hit', label: 'Hit', map: CLEAR },
  { signal: 'ship.lamp.misl', label: 'Missile', map: CLEAR },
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
      needs: forSeat(driving, 'pilot'),
      elements: [
        speedDial([0, 0, 13, 17]),
        { ...heading, at: [13, 0, 11, 8] },
        { ...load, size: 'l', at: [14, 9, 10, 8] },
        { ...lights, at: [0, 18, 8, 6] },
        { ...ping, at: [8, 18, 8, 6] },
        { ...starmap, at: [16, 18, 8, 6] },
      ],
      shapes: {
        strip: {
          elements: [
            speedDial([0, 0, 9, 24]),
            { ...heading, at: [9, 0, 8, 13] },
            { ...load, size: 'l', at: [9, 14, 8, 10] },
            { ...lights, at: [18, 0, 6, 8] },
            { ...ping, at: [18, 8, 6, 8] },
            { ...starmap, at: [18, 16, 6, 8] },
          ],
        },
        tall: {
          elements: [
            speedDial([0, 0, 24, 9]),
            { ...heading, at: [0, 9, 24, 3] },
            { ...load, size: 'l', at: [0, 12, 24, 3] },
            { ...lights, at: [0, 15, 24, 3] },
            { ...ping, at: [0, 18, 24, 3] },
            { ...starmap, at: [0, 21, 24, 3] },
          ],
        },
        column: {
          elements: [
            speedDial([0, 0, 24, 9]),
            { ...heading, at: [0, 9, 24, 3] },
            { ...load, size: 'l', at: [0, 12, 24, 3] },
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
      size: { default: [10, 4], min: [9, 3], max: [20, 8] },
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
      size: { default: [12, 4], min: [10, 3], max: [24, 6] },
      needs: driving,
      elements: [lamps(3)],
      shapes: {
        tall: { elements: [lamps(2)] },
        column: { elements: [lamps(1)] },
      },
    },
  },
});
