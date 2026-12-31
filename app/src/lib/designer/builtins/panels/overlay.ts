/**
 * Built-in panels: slim parts for overlays (docs/plans/specs/overlay-designer.md, "No box"). Each is
 * one line or a few thin bars, made to stand near the middle of the view without its box: short
 * names, no more than four figures. They are panels like any other and work on a cockpit too.
 * Read-only data; one author at a time owns this file.
 */
import type { BarEl, LampItem, ReadoutEl } from '../../panel.ts';
import { gunSeat, inShip, panels } from '../_panels.ts';

/** The limits of the alert rules for the same values. */
const HULL: BarEl['tones'] = [{ below: 0.26, tone: 'danger' }, { below: 0.51, tone: 'warn' }];
const SHIELD: BarEl['tones'] = [{ below: 0.01, tone: 'danger' }, { below: 0.26, tone: 'warn' }];
const SPENT: BarEl['tones'] = [{ below: 0.015, tone: 'danger' }, { below: 0.255, tone: 'warn' }];
const speed = { kind: 'readout', size: 'l', signal: 'ship.speed', label: 'Speed', format: 'int', unit: 'm/s' } satisfies Omit<ReadoutEl, 'at'>;
const height = { kind: 'readout', size: 'l', signal: 'ship.altitude_radar', label: 'To ground', format: 'distance' } satisfies Omit<ReadoutEl, 'at'>;
const climb = { kind: 'readout', size: 'l', signal: 'ship.vertical_speed', label: 'Climb', format: 'int', unit: 'm/s', tones: [{ below: -50, tone: 'danger' }, { below: -15, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const g = { kind: 'readout', size: 'l', signal: 'ship.g', label: 'G now', format: '1dp', tones: [{ above: 8.95, tone: 'danger' }, { above: 6, tone: 'warn' }] } satisfies Omit<ReadoutEl, 'at'>;
const hull = { kind: 'bar', signal: 'ship.hull', label: 'Hull', tones: HULL, hit: true } satisfies Omit<BarEl, 'at'>;
const shield = { kind: 'bar', signal: 'ship.shield', label: 'Shields', tones: SHIELD, hit: true } satisfies Omit<BarEl, 'at'>;
const boost = { kind: 'bar', signal: 'ship.boost', label: 'Boost', tones: SPENT } satisfies Omit<BarEl, 'at'>;
const count = (signal: string, label: string): Omit<ReadoutEl, 'at'> => ({ kind: 'readout', size: 'l', signal, label, format: 'int', tones: [{ below: 0.5, tone: 'danger' }, { below: 3.5, tone: 'warn' }] });
const TURRET: LampItem[] = [
  { signal: 'control.weapons.gimbals', label: 'Gimbals', map: { FREE: 'Free', LOCKED: 'Locked' } },
  { signal: 'control.weapons.pip_lag', label: 'Pip', map: { LEAD: 'Lead', LAG: 'Lag' } },
  { signal: 'control.power.weapons', label: 'Weapons', map: { ON: 'On', OFF: 'Off' } },
];

export default panels({
  id: 'overlay',
  label: 'Slim parts for overlays',
  order: 98,
  panels: {
    'builtin-slim-flight': {
      name: 'Flight line',
      title: 'Flight',
      size: { default: [12, 2], min: [10, 2], max: [24, 4] },
      needs: inShip,
      elements: [{ ...speed, at: [0, 0, 7, 24] }, { ...height, at: [7, 0, 7, 24] }, { ...climb, at: [14, 0, 6, 24] }, { ...g, at: [20, 0, 4, 24] }],
    },
    'builtin-slim-defence': {
      name: 'Shields, hull and boost bars',
      title: 'Defence',
      size: { default: [7, 4], min: [6, 4], max: [16, 8] },
      needs: inShip,
      elements: [{ ...shield, at: [0, 0, 24, 8] }, { ...hull, at: [0, 8, 24, 8] }, { ...boost, at: [0, 16, 24, 8] }],
    },
    'builtin-slim-arms': {
      name: 'Guns and decoys line',
      title: 'Arms',
      size: { default: [8, 2], min: [7, 2], max: [24, 4] },
      needs: gunSeat,
      elements: [{ kind: 'readout', size: 'l', signal: 'ship.guns.ready', label: 'Guns', format: 'int', at: [0, 0, 8, 24] }, { ...count('ship.countermeasures.decoy', 'Decoys'), at: [8, 0, 8, 24] }, { ...count('ship.countermeasures.noise', 'Noise'), at: [16, 0, 8, 24] }],
    },
    'builtin-slim-landing': {
      name: 'Landing line',
      title: 'Landing',
      size: { default: [12, 2], min: [10, 2], max: [24, 4] },
      needs: inShip,
      elements: [{ ...height, at: [0, 0, 8, 24] }, { ...climb, at: [8, 0, 8, 24] }, { kind: 'readout', size: 'l', signal: 'control.gear', label: 'Gear', format: 'text', map: { UP: 'Up', DEPLOYING: 'Moving', DOWN: 'Down', RETRACTING: 'Moving' }, at: [16, 0, 8, 24] }],
    },
    'builtin-slim-jump': {
      name: 'Jump line',
      title: 'Jump',
      size: { default: [12, 3], min: [10, 3], max: [24, 5] },
      needs: inShip,
      elements: [
        { kind: 'timer', size: 'l', signal: 'ship.quantum.eta', label: 'Arrival', at: [0, 0, 12, 14] },
        { kind: 'readout', size: 'l', signal: 'ship.quantum.distance', label: 'Left', format: 'distance', at: [12, 0, 12, 14] },
        { kind: 'bar', signal: 'ship.quantum.progress', label: 'Way done', at: [0, 14, 24, 10] },
      ],
    },
    'builtin-slim-body': {
      name: 'Health and oxygen bars',
      title: 'You',
      size: { default: [7, 4], min: [6, 4], max: [16, 8] },
      elements: [
        { kind: 'bar', signal: 'actor.health', label: 'Health', tones: [{ below: 0.31, tone: 'danger' }, { below: 0.51, tone: 'warn' }], at: [0, 0, 24, 9] },
        { kind: 'bar', signal: 'actor.oxygen', label: 'Oxygen', tones: [{ below: 0.26, tone: 'danger' }], at: [0, 9, 24, 9] },
      ],
    },
    'builtin-slim-turret': {
      name: 'Turret line',
      title: 'Turret',
      size: { default: [10, 2], min: [9, 2], max: [24, 4] },
      needs: gunSeat,
      elements: [{ kind: 'lamps', columns: 3, items: TURRET, at: [0, 0, 24, 24] }],
    },
    'builtin-slim-session': {
      name: 'Session line',
      title: 'This session',
      size: { default: [14, 2], min: [12, 2], max: [24, 4] },
      elements: [
        { kind: 'clock', size: 'l', zone: 'session', label: 'Played', at: [0, 0, 7, 24] },
        { kind: 'readout', size: 'l', signal: 'mission.session.completed', label: 'Contracts done', format: 'int', at: [7, 0, 7, 24] },
        { kind: 'readout', size: 'l', signal: 'mission.session.ships_lost', label: 'Ships lost', format: 'int', at: [14, 0, 5, 24] },
        { kind: 'readout', size: 'l', signal: 'mission.session.deaths', label: 'Deaths', format: 'int', at: [19, 0, 5, 24] },
      ],
    },
  },
});
