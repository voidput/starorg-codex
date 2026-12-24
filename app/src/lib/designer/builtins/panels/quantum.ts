/** Built-in panels: quantum (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { inShip, panels } from '../_panels.ts';

export default panels({
  id: 'quantum',
  label: 'Quantum',
  order: 50,
  panels: {
    'builtin-quantum': {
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
    },
  },
});
