/**
 * Built-in panels: this PC only (docs/plans/specs/v2-panel-designer.md, "The names of places, on this
 * PC only"). They read `pc.*` (lib/designer/pcValues.ts): on a stream, a phone, an overlay or over the
 * relay they say "Not shown here", so no ready-made design for one of those holds them. No rule may
 * read a `pc.*` value; what comes and goes does by the bus. Read-only data; one author at a time
 * owns this file.
 */
import type { ReadoutEl, Rect } from '../../panel.ts';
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
    'builtin-qt-climb': {
      name: 'Climb height',
      title: 'Climb height',
      size: { default: [10, 2], min: [6, 2], max: [24, 6] },
      needs: { context: ['ship', 'quantum', 'mining', 'salvage'], empty: 'No ship' },
      elements: [{ kind: 'qt_floor', at: [0, 0, 24, 24], size: 'l' }],
    },
  },
});
