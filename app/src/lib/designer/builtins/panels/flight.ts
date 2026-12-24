/** Built-in panels: flight (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { inShip, panels } from '../_panels.ts';

export default panels({
  id: 'flight',
  label: 'Flight',
  order: 20,
  panels: {
    'builtin-speed': {
      name: 'Speed',
      title: 'Speed',
      size: { default: [6, 4], min: [4, 3], max: [12, 8] },
      needs: inShip,
      elements: [
        { kind: 'readout', at: [0, 0, 24, 14], signal: 'ship.speed', format: 'int', unit: 'm/s', label: 'SCM speed', tones: [{ above: 1200, tone: 'warn' }] },
        { kind: 'tape', at: [0, 14, 24, 10], signal: 'ship.speed', step: 50, span: 400 },
      ],
    },
    'builtin-heading': {
      name: 'Heading',
      title: 'Heading',
      size: { default: [6, 5], min: [4, 4], max: [12, 12] },
      needs: inShip,
      elements: [
        { kind: 'compass', at: [0, 0, 24, 24], signal: 'ship.heading' },
      ],
    },
    'builtin-altitude': {
      name: 'Altitude',
      title: 'Altitude',
      size: { default: [6, 6], min: [4, 4], max: [12, 12] },
      needs: inShip,
      elements: [
        { kind: 'readout', at: [0, 0, 24, 8], signal: 'ship.altitude', format: 'distance', label: 'Altitude' },
        { kind: 'tape', at: [0, 8, 24, 8], signal: 'ship.altitude', step: 100, span: 2000 },
        { kind: 'readout', at: [0, 16, 24, 8], signal: 'ship.vertical_speed', format: 'int', unit: 'm/s', label: 'Vertical', tones: [{ below: -50, tone: 'warn' }] },
      ],
    },
    'builtin-g': {
      name: 'G-force',
      title: 'G',
      size: { default: [4, 4], min: [3, 3], max: [8, 8] },
      needs: inShip,
      elements: [
        { kind: 'readout', at: [0, 0, 24, 14], signal: 'ship.g', format: '1dp', unit: 'G', label: 'Now', tones: [{ above: 9, tone: 'danger' }, { above: 6, tone: 'warn' }] },
        { kind: 'readout', at: [0, 14, 24, 10], signal: 'ship.g_peak', format: '1dp', unit: 'G', label: 'Peak' },
      ],
    },
    'builtin-assists': {
      name: 'Flight assists',
      title: 'Assists',
      size: { default: [8, 4], min: [6, 3], max: [16, 8] },
      needs: inShip,
      elements: [
        {
          kind: 'lamps',
          at: [0, 0, 24, 24],
          columns: 2,
          items: [
            { signal: 'control.master_mode', label: 'Mode' },
            { signal: 'control.ifcs.g_safe', label: 'G-safe' },
            { signal: 'control.ifcs.esp', label: 'ESP' },
            { signal: 'control.ifcs.decoupled', label: 'Coupling', map: { COUPLED: 'Coupled', DECOUPLED: 'Decoupled' } },
          ],
        },
      ],
    },
  },
});
