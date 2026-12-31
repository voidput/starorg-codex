/**
 * Conduit: slate and teal: a narrow band whose small rounded corner turns into a side rail of graduated
 * teal and slate blocks in a long-short rhythm with one rust marker, the title in the band, pill
 * buttons, segmented gauges and row readouts. Our own palette and proportion, not a copy of any
 * screen style.
 */
import { builtinLook } from '../_looks.ts';

export default builtinLook('conduit', 70, 'Conduit', 'Slate and teal: a band into a rail, pills', {
  bg: '#06090c',
  surface: '#0b1116',
  edge: '#2f9e8f',
  heading: '#7fd8c8',
  muted: '#93a7b3',
  text: '#e6eef2',
  accent: '#2f9e8f',
  on_accent: '#03110e',
  track: '#2f9e8f33',
  ok: '#5fd39a',
  warn: '#f0c75e',
  danger: '#ff6b6b',
}, {
  shape: { corner: 'round', radius: 8, edge_width: 3, pad: 8, gap: 6 },
  type: { face: 'inter', label_size: 11, value_size: 22, caps: true },
  effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'none' },
  frame: { frame: 'elbow', title_at: 'bar', rail: 'left', rail_colors: ['#2f9e8f', '#24706a', '#3b5566', '#2f9e8f', '#c4553f'], rail_marks: 'on', frame_marks: 'off', edge_double: 'off' },
  variants: { instrument: 'slab', bar: 'segments', gauge: 'segments', readout: 'row', lamp: 'dot', button: 'pill', tape: 'ladder' },
});
