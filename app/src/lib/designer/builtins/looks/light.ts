/** The stream overlay's light theme as a look: its own colour values (app/src/overlay.css, graphic style). */
import { overlayLook } from '../_looks.ts';

export default overlayLook('light', 30, 'Light', 'The overlay, light plate', {
  bg: '#f8fafc00',
  surface: '#f8fafcc7',
  edge: '#10161d33',
  heading: '#10161d',
  muted: '#3a4550',
  text: '#10161d',
  accent: '#0a6c9c',
  on_accent: '#ffffff',
  track: '#10161d24',
  ok: '#0d7a46',
  warn: '#8a5a00',
  danger: '#b4121b',
});
