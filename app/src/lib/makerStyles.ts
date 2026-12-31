/**
 * The ship makers with a style of their own and the class names they are known by: the table of
 * makerTheme.ts, apart from what puts it on the app. Pure.
 */
export const MAKER_IDS = ['aegis', 'anvil', 'drake', 'esperia', 'gatac', 'kruger', 'mirai', 'origin', 'rsi', 'misc'] as const;
export type MakerId = (typeof MAKER_IDS)[number];
/** A ship seen: one of the styled makers, or `other` (a ship whose maker has no style). */
export type MakerSeen = MakerId | 'other';

/** How a widget's frame is drawn (app/src/styles/maker-borders.css, `data-maker-border`). */
export type MakerBorder = 'rail' | 'brackets' | 'brackets-dots' | 'round' | 'hex-top' | 'rounded' | 'slant' | 'notched';

export interface MakerStyle {
  id: MakerId;
  name: string;
  border: MakerBorder;
  /** Line weight in CSS px. */
  weight: number;
  /** The HUD colour, `#RRGGBB`. */
  color: string;
  /** Drake's amber glass behind the cards, `#RRGGBB` at `glassAlpha`; null: none. */
  glass: string | null;
  glassAlpha: number;
  /** In words, for the guide and the setting's hint. */
  shape: string;
}

/** The reference sheet "Maker border styles, v2" (credit: AdobeWan AVS). Values exactly as given. */
export const MAKER_STYLES: Record<MakerId, MakerStyle> = {
  aegis: { id: 'aegis', name: 'Aegis', border: 'rail', weight: 1, color: '#6EDFF3', glass: null, glassAlpha: 0, shape: 'Rail; the thick side follows the position' },
  anvil: { id: 'anvil', name: 'Anvil', border: 'brackets', weight: 1.5, color: '#5FFAEE', glass: null, glassAlpha: 0, shape: 'Brackets' },
  drake: { id: 'drake', name: 'Drake', border: 'brackets-dots', weight: 2.5, color: '#E59A3C', glass: '#C47412', glassAlpha: 0.3, shape: 'Brackets with corner dots, amber glass' },
  esperia: { id: 'esperia', name: 'Esperia', border: 'round', weight: 2, color: '#FC7057', glass: null, glassAlpha: 0, shape: 'Round brackets' },
  gatac: { id: 'gatac', name: 'Gatac', border: 'hex-top', weight: 1, color: '#776EFF', glass: null, glassAlpha: 0, shape: 'Hexagon with a full top bar' },
  kruger: { id: 'kruger', name: 'Kruger', border: 'rounded', weight: 2, color: '#95FDDC', glass: null, glassAlpha: 0, shape: 'Rounded, all sides' },
  mirai: { id: 'mirai', name: 'Mirai', border: 'slant', weight: 1, color: '#3AC2EE', glass: null, glassAlpha: 0, shape: 'Slanted by position' },
  origin: { id: 'origin', name: 'Origin', border: 'round', weight: 1, color: '#92C7FB', glass: null, glassAlpha: 0, shape: 'Round brackets' },
  rsi: { id: 'rsi', name: 'RSI', border: 'notched', weight: 2, color: '#C3E4FF', glass: null, glassAlpha: 0, shape: 'Notched, left and right' },
  misc: { id: 'misc', name: 'MISC', border: 'round', weight: 3, color: '#F1D256', glass: null, glassAlpha: 0, shape: 'Round brackets' },
};

/** The game's manufacturer code at the start of a ship class -> maker. */
const PREFIX: Record<string, MakerId> = {
  AEGS: 'aegis',
  ANVL: 'anvil',
  DRAK: 'drake',
  ESPR: 'esperia',
  GAMA: 'gatac',
  KRIG: 'kruger',
  MRAI: 'mirai',
  ORIG: 'origin',
  RSI: 'rsi',
  MISC: 'misc',
};

export const isMakerId = (v: unknown): v is MakerId => typeof v === 'string' && (MAKER_IDS as readonly string[]).includes(v);

/** The maker of a ship class (`DRAK_Cutlass_Black` -> drake); `other` for a ship without a style; null: no ship. */
export function makerOfClass(cls: string | null | undefined): MakerSeen | null {
  const c = (cls ?? '').trim();
  if (!c) return null;
  const code = c.split('_', 1)[0]!.toUpperCase();
  return PREFIX[code] ?? 'other';
}
