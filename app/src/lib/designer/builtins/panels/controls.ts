/** Built-in panels: controls (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { inShip, panels } from '../_panels.ts';

export default panels({
  id: 'controls',
  label: 'Controls',
  order: 90,
  panels: {
    'builtin-gear-lights': {
      name: 'Gear and lights',
      title: 'Gear and lights',
      size: { default: [6, 3], min: [4, 3], max: [12, 6] },
      needs: inShip,
      elements: [
        { kind: 'button', at: [0, 0, 12, 24], action: 'v_toggle_landing_system', label: 'Gear', state: 'control.gear' },
        { kind: 'button', at: [12, 0, 12, 24], action: 'v_lights', label: 'Lights', state: 'control.lights' },
      ],
    },
  },
});
