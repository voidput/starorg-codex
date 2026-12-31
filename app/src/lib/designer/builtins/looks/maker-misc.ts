/** MISC: a thick band round one big curve into a side rail, round lights and buttons, open arcs: a hauler's rounded cab. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: MISC's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.misc.color.toLowerCase();
const dim = (part: number) => mixHex('#090d13', C, part).toLowerCase();

export default makerLook(
  'misc',
  148,
  'Thick curved band into a side rail',
  {
    shape: { corner: 'round', radius: 16, edge_width: 4, pad: 10, gap: 8 },
    type: { face: 'inter', label_size: 12, value_size: 24, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'slide' },
    frame: { frame: 'elbow', title_at: 'bar', rail: 'left', rail_colors: [C, dim(0.45)], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'hairline', bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ticks' },
  },
  { warn: '#ff9a3d' },
);
