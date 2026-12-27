/**
 * Built-in panels: your team (docs/plans/specs/relay-party-fleet.md 12). They have no title: a team
 * part has its own header, and each row its own plate, so over a stream or a game picture nothing
 * else is drawn. Read-only data; one author at a time owns this file.
 */
import { panels } from '../_panels.ts';

export default panels({
  id: 'team',
  label: 'Team',
  order: 45,
  panels: {
    'builtin-party': {
      name: 'Party',
      size: { default: [8, 9], min: [5, 3], max: [24, 12] },
      elements: [{ kind: 'party', at: [0, 0, 24, 24], size: 'full' }],
      shapes: { column: { elements: [{ kind: 'party', at: [0, 0, 24, 24], size: 'compact' }] } },
    },
    'builtin-party-compact': {
      name: 'Party, one line each',
      size: { default: [8, 6], min: [5, 3], max: [24, 12] },
      elements: [{ kind: 'party', at: [0, 0, 24, 24], size: 'compact' }],
    },
    'builtin-party-strip': {
      name: 'Party strip',
      size: { default: [24, 3], min: [6, 2], max: [24, 6] },
      elements: [{ kind: 'party', at: [0, 0, 24, 24], size: 'strip' }],
    },
    'builtin-my-squad': {
      name: 'My squad',
      size: { default: [6, 3], min: [5, 2], max: [24, 6] },
      elements: [{ kind: 'squad', at: [0, 0, 24, 24] }],
    },
    'builtin-fleet': {
      name: 'Fleet list',
      size: { default: [8, 5], min: [5, 3], max: [24, 12] },
      elements: [{ kind: 'fleet', at: [0, 0, 24, 24], size: 'full' }],
    },
    'builtin-called-target': {
      name: 'Called target',
      size: { default: [6, 2], min: [5, 2], max: [24, 4] },
      elements: [{ kind: 'target', at: [0, 0, 24, 24] }],
    },
    'builtin-need-help': {
      name: 'Need help',
      size: { default: [6, 4], min: [5, 3], max: [24, 8] },
      elements: [{ kind: 'help', at: [0, 0, 24, 24] }],
    },
  },
});
