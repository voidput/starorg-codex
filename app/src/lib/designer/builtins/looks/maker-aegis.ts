/** Aegis: a thin box hung on one solid rail, arcs and plain figures; the navy grey of a gunship with one bright line. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: Aegis's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.aegis.color.toLowerCase();

export default makerLook(
  'aegis',
  100,
  'One solid rail, thin box',
  {
    shape: { corner: 'square', radius: 0, edge_width: 1, pad: 12, gap: 8 },
    type: { face: 'inter', label_size: 12, value_size: 24, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'box', title_at: 'inside', rail: 'left', rail_colors: [C], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  },
);
