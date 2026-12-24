/** Built-in panels: status (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { panels } from '../_panels.ts';

export default panels({
  id: 'status',
  label: 'Status',
  order: 100,
  panels: {
    'builtin-alerts': {
      name: 'Alerts',
      title: 'Alerts',
      size: { default: [6, 4], min: [4, 3], max: [12, 8] },
      elements: [
        { kind: 'lamp', at: [0, 0, 24, 10], signal: 'alert.active.severity', label: 'Now', icon: 'bell', map: { none: 'All clear', info: 'Info', warn: 'Warning', critical: 'Critical' } },
        { kind: 'readout', at: [0, 10, 12, 14], signal: 'alert.active.count', label: 'Active', format: 'int', tones: [{ above: 0, tone: 'warn' }] },
        { kind: 'list', at: [12, 10, 12, 14], signal: 'alert.fired', rows: 4 },
      ],
    },
  },
});
