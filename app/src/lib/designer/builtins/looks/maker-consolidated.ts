/** Consolidated Outland: a band that turns down the right side into uneven blocks, a monospaced face, cut meters: built from parts. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: Consolidated Outland's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.consolidated.color.toLowerCase();
const dim = (part: number) => mixHex('#090d13', C, part).toLowerCase();

export default makerLook(
  'consolidated',
  112,
  'Band into a right rail of odd blocks',
  {
    shape: { corner: 'round', radius: 6, edge_width: 2, pad: 10, gap: 8 },
    type: { face: 'jetbrains_mono', label_size: 13, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'elbow', title_at: 'bar', rail: 'right', rail_colors: [dim(0.55), C, dim(0.3), dim(0.75)], rail_marks: 'on', frame_marks: 'off', edge_double: 'off' },
    variants: { instrument: 'scope', bar: 'segments', gauge: 'segments', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ticks' },
  },
);
