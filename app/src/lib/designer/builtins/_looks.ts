/**
 * What a file under ./looks exports: `export default builtinLook(id, order, name, note, colours, parts)`.
 * Every look passes `checkLook` (tests/designerbuiltins.test.ts). Ids never change or go away (a
 * saved design names them). look.ts reads these files, so nothing here imports a value from it.
 */
import { contrast, hexToRgb, mixHex, onAccent, rgbToHex } from '../../makerTheme.ts';
import { LOOK_MAKERS, type LookMakerId } from '../makers.ts';
import type { ColourToken, Look, LookPalette } from '../look.ts';

export const LOOK_FORMAT = 'starorg-codex-look';
export const LOOK_VERSION = 1;

export type LookParts = Omit<Look, 'format' | 'version' | 'name' | 'colour' | 'floor'>;
export interface BuiltinLook {
  id: string;
  /** Place in the lists, smallest first: our own up to 90, the ship makers from 100. */
  order: number;
  /** A few words for the list of looks. */
  note: string;
  look: Look;
  /** Made to dress a whole cockpit: first in the Theme pickers. */
  theme?: true;
}

export function builtinLook(id: string, order: number, name: string, note: string, colour: Record<ColourToken, string>, parts: LookParts): BuiltinLook {
  return { id, order, note, look: { format: LOOK_FORMAT, version: LOOK_VERSION, name, colour, ...parts, floor: 'on' } };
}

/**
 * A theme for a whole cockpit (order 71 to 99): a look with a palette, its first accent the look's
 * own. The colours and shapes are ours; none follows a design from a film, a game or a product.
 */
export function themeLook(id: string, order: number, name: string, note: string, colour: Omit<Record<ColourToken, string>, 'accent' | 'edge' | 'track'>, palette: LookPalette, parts: Omit<LookParts, 'palette'>): BuiltinLook {
  const accent = palette.accents[0]!;
  return { ...builtinLook(id, order, name, note, { ...colour, accent, edge: accent, track: `${accent}2e` }, { ...parts, palette }), theme: true };
}

/**
 * One of the stream overlay's three themes: text, dim (muted), accent, track, edge, the tones, the
 * plate (surface, 65 % dark, 78 % light, over a see-through bg) and the ink on filled parts
 * (on_accent). Alphas are rounded to 8 bits.
 */
export function overlayLook(id: string, order: number, name: string, note: string, colour: Record<ColourToken, string>): BuiltinLook {
  return builtinLook(id, order, name, note, colour, {
    shape: { corner: 'round', radius: 3, edge_width: 1, pad: 8, gap: 8 },
    type: { face: 'inter', label_size: 14, value_size: 18, caps: true },
    effects: { glow: 0, glow_on: 'edges', scan: 0, backdrop: 'none', motion: 'fade' },
    frame: { frame: 'bracket', title_at: 'inside', rail: 'off', rail_colors: [], rail_marks: 'off', frame_marks: 'off', edge_double: 'off' },
    variants: { bar: 'solid', gauge: 'arc', readout: 'plain', lamp: 'dot', button: 'flat', tape: 'ticks' },
  });
}

/** `color` moved towards white until it reads at `need`:1 on `on`. */
function legible(color: string, on: string, need: number): string {
  for (let a = 0; a <= 1; a += 0.04) {
    const c = mixHex(color, '#FFFFFF', a);
    if (contrast(c, on) >= need) return c.toLowerCase();
  }
  return '#ffffff';
}

/**
 * A ship maker's look (`maker-<id>`, listed from order 100), from the app's own maker data
 * (../makers.ts: the colour, Drake's glass) and nothing else: no logo, no artwork. The colours are worked out from the maker's: a near-black ground and a plate with a
 * little of it, headings and small words in it, figures almost white. The file picks the frame and
 * the variants (for the ten of lib/makerTheme.ts, the closest to its `shape`), and replaces a tone that would look
 * like the maker's own colour (`tones`).
 */
export function makerLook(id: LookMakerId, order: number, note: string, parts: LookParts, tones: Partial<Pick<Record<ColourToken, string>, 'ok' | 'warn' | 'danger' | 'muted' | 'text'>> = {}): BuiltinLook {
  const m = LOOK_MAKERS[id];
  const bg = mixHex('#04060A', m.color, 0.03);
  const surface = m.glass ? mixHex('#090B10', m.glass, m.glassAlpha * 0.5) : mixHex('#090D13', m.color, 0.06);
  const accent = m.color.toLowerCase();
  const [r, g, b] = hexToRgb(m.color);
  return builtinLook(`maker-${id}`, order, m.name, note, {
    bg: bg.toLowerCase(),
    surface: surface.toLowerCase(),
    edge: mixHex(surface, m.color, 0.55).toLowerCase(),
    heading: legible(m.color, surface, 7),
    muted: legible(mixHex(m.color, '#AEB8C4', 0.62), surface, 6),
    text: mixHex('#FFFFFF', rgbToHex([r, g, b]), 0.07).toLowerCase(),
    accent,
    on_accent: onAccent(m.color).toLowerCase(),
    track: `${accent}2b`,
    ok: '#5ee0a0',
    warn: '#ffc83d',
    danger: '#ff5a5f',
    ...tones,
  }, parts);
}
