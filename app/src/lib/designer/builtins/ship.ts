/** Built-in panels: the ship's state (docs/plans/specs/v2-panel-designer.md 4). Read-only. */
import type { Panel } from '../panel.ts';

const inShip: NonNullable<Panel['needs']> = { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' };

export const fuel = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Fuel',
  title: 'Fuel',
  size: { default: [6, 4], min: [4, 3], max: [12, 8] },
  needs: inShip,
  elements: [
    { kind: 'bar', at: [0, 0, 24, 12], signal: 'ship.fuel.hydrogen', label: 'Hydrogen', tones: [{ below: 0.15, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
    { kind: 'bar', at: [0, 12, 24, 12], signal: 'ship.fuel.quantum', label: 'Quantum', tones: [{ below: 0.15, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
  ],
} satisfies Panel;

export const hull = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Hull',
  title: 'Hull',
  size: { default: [4, 5], min: [3, 4], max: [8, 10] },
  needs: inShip,
  elements: [{ kind: 'gauge', at: [0, 0, 24, 24], signal: 'ship.hull', label: 'Hull', sweep: 240, tones: [{ below: 0.3, tone: 'danger' }, { below: 0.5, tone: 'warn' }] }],
} satisfies Panel;

export const shields = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Shields',
  title: 'Shields',
  size: { default: [5, 6], min: [4, 4], max: [10, 12] },
  needs: inShip,
  elements: [
    { kind: 'shield', at: [0, 0, 24, 18], signal: 'ship.shield.faces', total: true },
    { kind: 'bar', at: [0, 18, 24, 6], signal: 'ship.shield', label: 'Total', tones: [{ below: 0.1, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
  ],
} satisfies Panel;

export const quantum = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Quantum',
  title: 'Quantum',
  size: { default: [6, 6], min: [4, 4], max: [12, 12] },
  needs: inShip,
  elements: [
    { kind: 'readout', at: [0, 0, 24, 6], signal: 'ship.quantum.state', label: 'Drive', map: { off: 'Off', idle: 'Ready', aligning: 'Aligning', traveling: 'In travel', cooldown: 'Cooling down' } },
    { kind: 'bar', at: [0, 6, 24, 5], signal: 'ship.quantum.spool', label: 'Spool' },
    { kind: 'bar', at: [0, 11, 24, 5], signal: 'ship.quantum.calibration', label: 'Calibration' },
    { kind: 'timer', at: [0, 16, 12, 8], signal: 'ship.quantum.eta', label: 'Arrival', done_text: 'Arrived' },
    { kind: 'readout', at: [12, 16, 12, 8], signal: 'ship.fuel.quantum', label: 'Fuel', format: 'percent', tones: [{ below: 0.15, tone: 'danger' }] },
  ],
} satisfies Panel;

export const countermeasures = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Countermeasures',
  title: 'Countermeasures',
  size: { default: [6, 3], min: [4, 2], max: [12, 6] },
  needs: inShip,
  elements: [
    { kind: 'readout', at: [0, 0, 12, 24], signal: 'ship.countermeasures.decoy', label: 'Decoys', format: 'int', tones: [{ is: 0, tone: 'warn' }] },
    { kind: 'readout', at: [12, 0, 12, 24], signal: 'ship.countermeasures.noise', label: 'Noise', format: 'int', tones: [{ is: 0, tone: 'warn' }] },
  ],
} satisfies Panel;
