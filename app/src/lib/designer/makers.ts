/**
 * The ship makers a screen design can take its look from: the ten the app's own theme styles
 * (lib/makerTheme.ts, their colours and lines from there) and seven more that only the designer
 * dresses. The seven colours are our own picks, chosen to be told apart from each other and from the
 * caution and warning tones; they follow no reference. The app's Appearance setting, LAN view and
 * the stream overlay's frames keep their ten. Pure; checked by tests/designerbuiltins.test.ts.
 */
import { MAKER_IDS, MAKER_STYLES, makerOfClass, type MakerId } from '../makerTheme.ts';

const MORE = {
  aopoa: { name: 'Aopoa', color: '#2FC7C0', codes: ['XNAA', 'XIAN'] },
  argo: { name: 'Argo', color: '#FF9466', codes: ['ARGO'] },
  banu: { name: 'Banu', color: '#D48AF0', codes: ['BANU'] },
  consolidated: { name: 'Consolidated Outland', color: '#F29BC1', codes: ['CNOU'] },
  crusader: { name: 'Crusader', color: '#5AA9FF', codes: ['CRUS'] },
  greycat: { name: 'Greycat', color: '#B7CF57', codes: ['GRIN'] },
  greys: { name: "Grey's Market", color: '#C2CAD6', codes: ['GLSN', 'GREY'] },
} as const;
export type LookMakerId = MakerId | keyof typeof MORE;

export interface LookMaker {
  name: string;
  /** `#RRGGBB`. */
  color: string;
  /** A tint behind the plates, and how much of it; null: the colour itself, faint. */
  glass: string | null;
  glassAlpha: number;
}

export const LOOK_MAKERS: Readonly<Record<LookMakerId, LookMaker>> = {
  ...(Object.fromEntries(MAKER_IDS.map((id) => [id, { name: MAKER_STYLES[id].name, color: MAKER_STYLES[id].color, glass: MAKER_STYLES[id].glass, glassAlpha: MAKER_STYLES[id].glassAlpha }])) as Record<MakerId, LookMaker>),
  ...(Object.fromEntries(Object.entries(MORE).map(([id, m]) => [id, { name: m.name, color: m.color, glass: null, glassAlpha: 0 }])) as Record<keyof typeof MORE, LookMaker>),
};
export const LOOK_MAKER_IDS = Object.keys(LOOK_MAKERS) as LookMakerId[];

/** The maker of a ship class (`ARGO_...` -> argo); `other` for one without a style; null: no ship. */
export function lookMakerOf(cls: string | null | undefined): LookMakerId | 'other' | null {
  const m = makerOfClass(cls);
  if (m !== 'other') return m;
  const code = (cls ?? '').trim().split('_', 1)[0]!.toUpperCase();
  for (const [id, x] of Object.entries(MORE)) if ((x.codes as readonly string[]).includes(code)) return id as LookMakerId;
  return 'other';
}
