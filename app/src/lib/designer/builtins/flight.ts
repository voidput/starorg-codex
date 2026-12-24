/** Built-in panels: flight (docs/plans/specs/v2-panel-designer.md 4, "Built-ins as data"). Read-only. */
import type { Panel } from '../panel.ts';

export const speed = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Speed',
  title: 'Speed',
  size: { default: [6, 4], min: [4, 3], max: [12, 8] },
  needs: { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
  elements: [
    { kind: 'readout', at: [0, 0, 24, 14], signal: 'ship.speed', format: 'int', unit: 'm/s', label: 'SCM speed', tones: [{ above: 1200, tone: 'warn' }] },
    { kind: 'tape', at: [0, 14, 24, 10], signal: 'ship.speed', step: 50, span: 400 },
  ],
} satisfies Panel;

export const heading = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Heading',
  title: 'Heading',
  size: { default: [6, 5], min: [4, 4], max: [12, 12] },
  needs: { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
  elements: [
    { kind: 'compass', at: [0, 0, 24, 18], signal: 'ship.heading' },
    { kind: 'readout', at: [0, 18, 24, 6], signal: 'ship.heading', format: 'heading', align: 'center' },
  ],
} satisfies Panel;

export const altitude = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Altitude',
  title: 'Altitude',
  size: { default: [6, 6], min: [4, 4], max: [12, 12] },
  needs: { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
  elements: [
    { kind: 'readout', at: [0, 0, 24, 8], signal: 'ship.altitude', format: 'distance', label: 'Altitude' },
    { kind: 'tape', at: [0, 8, 24, 8], signal: 'ship.altitude', step: 100, span: 2000 },
    { kind: 'readout', at: [0, 16, 24, 8], signal: 'ship.vertical_speed', format: 'int', unit: 'm/s', label: 'Vertical', tones: [{ below: -50, tone: 'warn' }] },
  ],
} satisfies Panel;

export const gforce = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'G-force',
  title: 'G',
  size: { default: [4, 4], min: [3, 3], max: [8, 8] },
  needs: { context: ['ship', 'ground', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
  elements: [
    { kind: 'readout', at: [0, 0, 24, 14], signal: 'ship.g', format: '1dp', unit: 'G', label: 'Now', tones: [{ above: 9, tone: 'danger' }, { above: 6, tone: 'warn' }] },
    { kind: 'readout', at: [0, 14, 24, 10], signal: 'ship.g_peak', format: '1dp', unit: 'G', label: 'Peak' },
  ],
} satisfies Panel;
