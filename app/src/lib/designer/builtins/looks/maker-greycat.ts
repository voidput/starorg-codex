/** Greycat: a chunky rounded box with a marked rail on the right and key-cap buttons: a yard tractor. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: Greycat's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.greycat.color.toLowerCase();
const dim = (part: number) => mixHex('#090d13', C, part).toLowerCase();

export default makerLook(
  'greycat',
  132,
  'Chunky box, marked rail at the right',
  {
    shape: { corner: 'round', radius: 8, edge_width: 3, pad: 10, gap: 8 },
    type: { face: 'inter', label_size: 13, value_size: 24, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
    frame: { frame: 'box', title_at: 'inside', rail: 'right', rail_colors: [C, dim(0.35), C, dim(0.35), C], rail_marks: 'on', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'slab', bar: 'segments', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'legend', tape: 'ticks' },
  },
  { warn: '#fff04d' },
);
