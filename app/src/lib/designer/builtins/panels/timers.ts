/**
 * Built-in panels: Timers (docs/plans/specs/v21-timers-sounds-links.md 1). They read `timers.*`,
 * which the app works out from this PC's clock with Live telemetry off too: the executive hangars
 * and the timers started on the Timers page. Read-only data; one author at a time owns this file.
 */
import { panels } from '../_panels.ts';

export default panels({
  id: 'timers',
  label: 'Timers',
  order: 85,
  panels: {
    'builtin-timers': {
      name: 'Hangars and timers',
      title: 'Timers',
      size: { default: [8, 4], min: [4, 2], max: [16, 10] },
      elements: [{ kind: 'timers', at: [0, 0, 24, 24] }],
    },
    'builtin-timers-started': {
      name: 'Timers you started',
      title: 'Timers',
      size: { default: [8, 3], min: [4, 2], max: [16, 10] },
      elements: [{ kind: 'timers', at: [0, 0, 24, 24], started: true }],
    },
  },
});
