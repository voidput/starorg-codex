/**
 * Built-in panels: Game log (docs/plans/specs/v2-panel-designer.md, "Adding built-ins"). What the
 * game's log says, as events, times and counts: never a name, a place, a ship or a contract.
 * Read-only data; one author at a time owns this file.
 */
import type { LampItem, ReadoutEl } from '../../panel.ts';
import { panels } from '../_panels.ts';

const place = { kind: 'readout', signal: 'game.log.place', label: 'Now', map: { menu: 'Menu', game: 'In game', arena: 'Arena' } } satisfies Omit<ReadoutEl, 'at'>;
const time = { kind: 'readout', signal: 'game.log.session_time', label: 'On this server', format: 'duration' } satisfies Omit<ReadoutEl, 'at'>;
const queue = { kind: 'readout', signal: 'game.log.queue_position', label: 'Queue', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;
const drops = { kind: 'readout', signal: 'game.log.disconnects', label: 'Disconnects', format: 'int' } satisfies Omit<ReadoutEl, 'at'>;

const SLOTS = [1, 2, 3, 4, 5, 6, 7, 8] as const;
const lamp = (n: number): LampItem => ({ signal: `game.log.watch${n}.active`, label: `Watch ${n}`, map: { true: 'Now', false: 'Quiet' } });

export default panels({
  id: 'gamelog',
  label: 'Game log',
  order: 110,
  panels: {
    'builtin-log-session': {
      name: 'Session from the log',
      title: 'Session',
      size: { default: [8, 4], min: [8, 3], max: [16, 8] },
      elements: [
        { ...time, size: 'l', at: [0, 0, 14, 13] },
        { ...place, at: [15, 0, 9, 13] },
        { ...queue, at: [0, 14, 11, 10] },
        { ...drops, at: [13, 14, 11, 10] },
      ],
      shapes: {
        strip: {
          elements: [
            { ...time, size: 'l', at: [0, 0, 7, 24] },
            { ...place, at: [7, 0, 5, 24] },
            { ...queue, at: [12, 0, 4, 24] },
            { ...drops, at: [16, 0, 8, 24] },
          ],
        },
        column: {
          elements: [
            { ...time, size: 'l', at: [0, 0, 24, 7] },
            { ...place, at: [0, 7, 24, 6] },
            { ...queue, at: [0, 13, 24, 5] },
            { ...drops, at: [0, 18, 24, 6] },
          ],
        },
      },
    },
    'builtin-log-events': {
      name: 'Recent events',
      title: 'Recent events',
      size: { default: [8, 5], min: [6, 3], max: [16, 12] },
      elements: [{ kind: 'list', signal: 'game.log.last_event', rows: 6, at: [0, 0, 24, 24] }],
    },
    'builtin-log-watches': {
      name: 'Log watches',
      title: 'Log watches',
      size: { default: [12, 4], min: [10, 4], max: [20, 8] },
      elements: [{ kind: 'lamps', columns: 4, items: SLOTS.map(lamp), at: [0, 0, 24, 24] }],
      shapes: {
        tall: { elements: [{ kind: 'lamps', columns: 2, items: SLOTS.map(lamp), at: [0, 0, 24, 24] }] },
        column: { elements: [{ kind: 'lamps', columns: 2, items: SLOTS.map(lamp), at: [0, 0, 24, 24] }] },
      },
    },
  },
});
