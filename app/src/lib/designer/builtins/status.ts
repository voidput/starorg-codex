/** Built-in panels: the pilot, alerts and the tracked contract (docs/plans/specs/v2-panel-designer.md 4). Read-only. */
import type { Panel } from '../panel.ts';

/**
 * Vitals as the catalogue has them: the alert levels on the pilot's body (version 1 carries no
 * health or oxygen number).
 */
export const vitals = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Vitals',
  title: 'Vitals',
  size: { default: [8, 4], min: [6, 3], max: [16, 8] },
  elements: [
    {
      kind: 'lamps',
      at: [0, 0, 24, 24],
      columns: 3,
      items: [
        { signal: 'alert.health_low', label: 'Health', icon: 'heart' },
        { signal: 'alert.oxygen_low', label: 'Oxygen', icon: 'life-buoy' },
        { signal: 'alert.unbreathable', label: 'Air' },
        { signal: 'alert.hunger_low', label: 'Hunger' },
        { signal: 'alert.thirst_low', label: 'Thirst', icon: 'droplets' },
        { signal: 'alert.radiation', label: 'Radiation' },
      ],
    },
  ],
} satisfies Panel;

export const alertsSummary = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Alerts',
  title: 'Alerts',
  size: { default: [6, 4], min: [4, 3], max: [12, 8] },
  elements: [
    { kind: 'lamp', at: [0, 0, 24, 10], signal: 'alert.active.severity', label: 'Now', icon: 'bell', map: { none: 'All clear', info: 'Info', warn: 'Warning', critical: 'Critical' } },
    { kind: 'readout', at: [0, 10, 12, 14], signal: 'alert.active.count', label: 'Active', format: 'int', tones: [{ above: 0, tone: 'warn' }] },
    { kind: 'list', at: [12, 10, 12, 14], signal: 'alert.fired', rows: 4 },
  ],
} satisfies Panel;

export const tracker = {
  format: 'starorg-codex-panel',
  version: 1,
  name: 'Mission tracker',
  title: 'Contract',
  size: { default: [8, 3], min: [6, 3], max: [16, 6] },
  elements: [
    { kind: 'readout', at: [0, 0, 8, 24], signal: 'mission.tracked.objectives_done', label: 'Done', format: 'int' },
    { kind: 'readout', at: [8, 0, 8, 24], signal: 'mission.tracked.objectives_total', label: 'Of', format: 'int' },
    { kind: 'timer', at: [16, 0, 8, 24], signal: 'mission.tracked.ends_at', label: 'Ends in', done_text: 'Ended' },
  ],
} satisfies Panel;
