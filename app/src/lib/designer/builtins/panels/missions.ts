/** Built-in panels: missions (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). Read-only data; one author at a time owns this file. */
import { panels } from '../_panels.ts';

export default panels({
  id: 'missions',
  label: 'Missions',
  order: 80,
  panels: {
    'builtin-tracker': {
      name: 'Mission tracker',
      title: 'Contract',
      size: { default: [8, 3], min: [6, 3], max: [16, 6] },
      elements: [
        { kind: 'readout', at: [0, 0, 8, 24], signal: 'mission.tracked.objectives_done', label: 'Done', format: 'int' },
        { kind: 'readout', at: [8, 0, 8, 24], signal: 'mission.tracked.objectives_total', label: 'Of', format: 'int' },
        { kind: 'timer', at: [16, 0, 8, 24], signal: 'mission.tracked.ends_at', label: 'Ends in', done_text: 'Ended' },
      ],
    },
  },
});
