/** Built-in panels: ship systems (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { inShip, panels } from '../_panels.ts';

export default panels({
  id: 'systems',
  label: 'Ship systems',
  order: 30,
  panels: {
    'builtin-fuel': {
      name: 'Fuel',
      title: 'Fuel',
      size: { default: [6, 4], min: [4, 3], max: [12, 8] },
      needs: inShip,
      elements: [
        { kind: 'bar', at: [0, 0, 24, 12], signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: [{ below: 0.15, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
        { kind: 'bar', at: [0, 12, 24, 12], signal: 'ship.fuel.quantum', label: 'Quantum', tones: [{ below: 0.15, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
      ],
    },
    'builtin-hull': {
      name: 'Hull',
      title: 'Hull',
      size: { default: [4, 5], min: [3, 4], max: [8, 10] },
      needs: inShip,
      elements: [{ kind: 'gauge', at: [0, 0, 24, 24], signal: 'ship.hull', label: 'Hull', sweep: 240, tones: [{ below: 0.3, tone: 'danger' }, { below: 0.5, tone: 'warn' }] }],
    },
    'builtin-power': {
      name: 'Power',
      title: 'Power',
      size: { default: [6, 4], min: [4, 3], max: [12, 8] },
      needs: inShip,
      elements: [
        {
          kind: 'lamps',
          at: [0, 0, 24, 24],
          columns: 2,
          items: [
            { signal: 'control.power.main', label: 'Main' },
            { signal: 'control.power.shields', label: 'Shields' },
            { signal: 'control.power.thrusters', label: 'Thrusters' },
            { signal: 'control.power.weapons', label: 'Weapons' },
          ],
        },
      ],
    },
    'builtin-lamps': {
      name: 'System lamps',
      title: 'Systems',
      size: { default: [10, 4], min: [6, 3], max: [24, 8] },
      needs: inShip,
      elements: [
        {
          kind: 'lamps',
          at: [0, 0, 24, 24],
          columns: 5,
          items: [
            { signal: 'ship.lamp.pwr', label: 'PWR' },
            { signal: 'ship.lamp.wpn', label: 'WPN' },
            { signal: 'ship.lamp.thr', label: 'THR' },
            { signal: 'ship.lamp.shld', label: 'SHLD' },
            { signal: 'ship.lamp.cool', label: 'COOL' },
            { signal: 'ship.lamp.qdrv', label: 'QDRV' },
            { signal: 'ship.lamp.radr', label: 'RADR' },
            { signal: 'ship.lamp.prox', label: 'PROX' },
            { signal: 'ship.lamp.hit', label: 'HIT' },
            { signal: 'ship.lamp.misl', label: 'MISL' },
          ],
        },
      ],
    },
  },
});
