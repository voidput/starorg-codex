/**
 * Operations: an operations board: near-black blue, thin cyan, orange kept for the one value that matters
 * (`warn`); square boxes, boxed readouts, segmented bars, tile lamps.
 */
import { builtinLook } from '../_looks.ts';

export default builtinLook('ops', 50, 'Operations', 'Operations board: cyan, orange for what matters', {
  bg: '#04070c',
  surface: '#0a111b',
  edge: '#3cc8e04d',
  heading: '#e8f7ff',
  muted: '#8db2c6',
  text: '#e8f7ff',
  accent: '#3cc8e0',
  on_accent: '#02121a',
  track: '#3cc8e024',
  ok: '#56d6a8',
  warn: '#ff9b3d',
  danger: '#ff5470',
}, {
  shape: { corner: 'square', radius: 0, edge_width: 1, pad: 10, gap: 10 },
  type: { face: 'inter', label_size: 11, value_size: 20, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'dots', motion: 'fade' },
  frame: { frame: 'box', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'tick', bar: 'segments', gauge: 'arc', readout: 'boxed', lamp: 'tile', button: 'flat', tape: 'ticks' },
});
