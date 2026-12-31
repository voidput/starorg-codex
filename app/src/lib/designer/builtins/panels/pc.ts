/**
 * Built-in panels: this PC only (docs/plans/specs/v2-panel-designer.md, "The names of places, on this
 * PC only"). They read `pc.*` (lib/designer/pcValues.ts): on a stream, a phone, an overlay or over the
 * relay they say "Not shown here", so no ready-made design for one of those holds them. No rule may
 * read a `pc.*` value; what comes and goes does by the bus. Read-only data; one author at a time
 * owns this file.
 */
import type { Element, ReadoutEl, Rect } from '../../panel.ts';
import type { Rule } from '../../rules.ts';
import { panels } from '../_panels.ts';

/** The game sends a kind only while a jump has a destination. */
const KIND = 'ship.quantum.destination_kind';
const GOING: Rule = { any: ['marker', 'world', 'station', 'surface', 'rocks'].map((is) => ({ signal: KIND, is })) };
const place = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.place', label: 'Place', at });
const to = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.destination', label: 'To', at });
/** The place, and beside or under it the destination while there is one. */
const both = (a: Rect, b: Rect) => ({ elements: [{ kind: 'stack' as const, at: [0, 0, 24, 24] as Rect, cases: [{ when: GOING, elements: [place(a), to(b)] }], else: [place([0, 0, 24, 24])] }] });
const under = both([0, 0, 24, 12], [0, 12, 24, 12]);

/** On a server, in the menu or in a match: what the log's `game.log.place` says, which a rule may read. */
const AT = (is: string): Rule => ({ signal: 'game.log.place', is });
const region = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.region', label: 'Region', size: 'l', at });
const shard = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.shard.number', label: 'Shard', size: 'l', at });
const time = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.server.time', label: 'Here for', format: 'duration', size: 'l', at });
const channel = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.channel', label: 'Channel', at });
const drops = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'game.log.disconnects', label: 'Drops', format: 'int', at });
const queue = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'game.log.queue_position', label: 'Queue', format: 'int', at });
const wait = (at: Rect): ReadoutEl => ({ kind: 'readout', signal: 'pc.queue.eta', label: 'Wait', format: 'duration', at });
/** `on`: the parts on a server; the words and `off` in the menu, the words alone in a match. */
const server = (on: Element[], words: Rect, off: Element[]) => ({
  elements: [
    {
      kind: 'stack' as const,
      at: [0, 0, 24, 24] as Rect,
      cases: [
        { when: AT('menu'), elements: [{ kind: 'text' as const, text: 'Not on a server', role: 'title' as const, size: 'l' as const, at: words }, ...off] },
        { when: AT('arena'), elements: [{ kind: 'text' as const, text: 'In an arena match', role: 'title' as const, size: 'l' as const, at: [0, 0, 24, 24] as Rect }] },
      ],
      else: on,
    },
  ],
});

export default panels({
  id: 'pc',
  label: 'This PC only',
  order: 57,
  panels: {
    // A line, as the warning line is: no title, so it is drawn bare (panel.ts `isBare`).
    'builtin-place': {
      name: 'Place',
      size: { default: [12, 1], min: [12, 1], max: [24, 4] },
      ...both([0, 0, 14, 24], [14, 0, 10, 24]),
      shapes: { wide: under, desk: under, tall: under, column: under },
    },
    // No ready-made cockpit has it: which server you are on is yours to put up.
    'builtin-server-info': {
      name: 'Server info',
      title: 'Server',
      size: { default: [12, 4], min: [8, 3], max: [24, 8] },
      // Few parts, for a small tile too: a panel's arrangement goes by its shape alone. The full id is
      // too long for one: it is in the picker for a panel of your own.
      ...server(
        [region([0, 0, 24, 8]), shard([0, 8, 9, 9]), time([9, 8, 15, 9]), channel([0, 17, 24, 7])],
        [0, 0, 24, 9],
        [channel([0, 9, 24, 7]), queue([0, 16, 12, 8]), wait([12, 16, 12, 8])],
      ),
      shapes: {
        strip: server(
          [region([0, 0, 7, 24]), shard([7, 0, 4, 24]), time([11, 0, 5, 24]), channel([16, 0, 4, 24]), drops([20, 0, 4, 24])],
          [0, 0, 12, 24],
          [channel([12, 0, 4, 24]), queue([16, 0, 4, 24]), wait([20, 0, 4, 24])],
        ),
        tall: server(
          [region([0, 0, 24, 6]), shard([0, 6, 24, 5]), time([0, 11, 24, 5]), channel([0, 16, 24, 4]), drops([0, 20, 24, 4])],
          [0, 0, 24, 8],
          [channel([0, 9, 24, 5]), queue([0, 14, 24, 5]), wait([0, 19, 24, 5])],
        ),
      },
    },
    'builtin-qt-climb': {
      name: 'Climb height',
      title: 'Climb height',
      size: { default: [10, 2], min: [6, 2], max: [24, 6] },
      needs: { context: ['ship', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
      elements: [{ kind: 'qt_floor', at: [0, 0, 24, 24], size: 'l' }],
    },
  },
});
