/** Built-in panels: combat (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { inShip, panels } from '../_panels.ts';

export default panels({
  id: 'combat',
  label: 'Combat',
  order: 40,
  panels: {
    'builtin-shields': {
      name: 'Shields',
      title: 'Shields',
      size: { default: [5, 6], min: [4, 4], max: [10, 12] },
      needs: inShip,
      elements: [
        { kind: 'shield', at: [0, 0, 24, 18], signal: 'ship.shield.faces', total: true },
        { kind: 'bar', at: [0, 18, 24, 6], signal: 'ship.shield', label: 'Total', tones: [{ below: 0.1, tone: 'danger' }, { below: 0.3, tone: 'warn' }] },
      ],
    },
    'builtin-countermeasures': {
      name: 'Countermeasures',
      title: 'Countermeasures',
      size: { default: [6, 3], min: [4, 2], max: [12, 6] },
      needs: inShip,
      elements: [
        { kind: 'readout', at: [0, 0, 12, 24], signal: 'ship.countermeasures.decoy', label: 'Decoys', format: 'int', tones: [{ is: 0, tone: 'warn' }] },
        { kind: 'readout', at: [12, 0, 12, 24], signal: 'ship.countermeasures.noise', label: 'Noise', format: 'int', tones: [{ is: 0, tone: 'warn' }] },
      ],
    },
  },
});
