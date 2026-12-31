/** Mirai: slanted plates with a two-part rail that runs into the slant, glowing figures in a wide face, closed rings. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: Mirai's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.mirai.color.toLowerCase();
const dim = (part: number) => mixHex('#090d13', C, part).toLowerCase();

export default makerLook(
  'mirai',
  144,
  'Slanted plates and rail, glowing figures',
  {
    shape: { corner: 'cut', radius: 0, edge_width: 2, pad: 8, gap: 8 },
    type: { face: 'orbitron', value_face: 'inter', label_size: 11, value_size: 22, caps: true },
    effects: { glow: 0.6, glow_on: 'all', scan: 0, backdrop: 'none', motion: 'slide' },
    frame: { frame: 'cut', title_at: 'inside', rail: 'right', rail_colors: [dim(0.4), C], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'wire', bar: 'segments', gauge: 'ring', readout: 'plain', lamp: 'dot', button: 'legend', tape: 'ladder' },
  },
);
