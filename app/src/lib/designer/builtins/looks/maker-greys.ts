/** Grey's Market: no frame, a rail of mismatched blocks, scan lines, a monospaced face: a second-hand screen. */
import { mixHex } from '../../../makerTheme.ts';
import { LOOK_MAKERS } from '../../makers.ts';
import { makerLook } from '../_looks.ts';

/** The rail: Grey's Market's colour and shades of it, nothing else. */
const C = LOOK_MAKERS.greys.color.toLowerCase();
const dim = (part: number) => mixHex('#090d13', C, part).toLowerCase();

export default makerLook(
  'greys',
  136,
  'Mismatched rail, scan lines',
  {
    shape: { corner: 'square', radius: 0, edge_width: 1, pad: 10, gap: 8 },
    type: { face: 'jetbrains_mono', label_size: 12, value_size: 22, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0.15, backdrop: 'dots', motion: 'none' },
    frame: { frame: 'none', title_at: 'inside', rail: 'left', rail_colors: [C, dim(0.3), dim(0.6), dim(0.2), dim(0.8), dim(0.45)], rail_marks: 'on', frame_marks: 'corners', edge_double: 'off' },
    variants: { instrument: 'scope', bar: 'segments', gauge: 'arc', readout: 'plain', lamp: 'tile', button: 'flat', tape: 'ticks' },
  },
  { muted: '#c3cad2', text: '#f4f7fa' },
);
