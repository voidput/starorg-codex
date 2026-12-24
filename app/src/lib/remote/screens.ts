/**
 * Screen designs on a paired device (docs/plans/specs/telemetry-lan-view.md, "Screens on
 * devices"): the PC's answers read as untrusted input, and the list's order for this device's
 * shape. The designs themselves go through the same parsers as a file does
 * (lib/designer/layouts.ts), in the Screens tab's own lazy part. Pure; node tests
 * (tests/remotescreens.test.ts).
 */
import type { InputKind, Shape } from '../designer/shapes.ts';

/** A screen of the list: a ready-made one (in the page itself) or one of the user's. */
export interface ScreenItem {
  id: string;
  name: string;
  /** What it is for (ready-made ones). */
  about: string;
  /** The shape it was made for, and those it has an arrangement of its own for. */
  shape: Shape | null;
  shapes: Shape[];
  made_for: InputKind | null;
  pages: number;
  own: boolean;
}

/** The page's way to the PC for screens (the signed transport, or the demo). */
export interface RemoteScreensApi {
  /** The user's own screens. */
  list(): Promise<ScreenItem[]>;
  /** One of them: `{ design, panels, looks }`, not checked yet. */
  one(id: string): Promise<unknown>;
  /** The signals to read while a screen is open; null: none. */
  want(ids: readonly string[] | null): void;
}

/** The screen that is open, kept on this device so a reload shows it again. */
export const REMOTE_SCREEN_KEY = 'starorg.remote.screen';

const SHAPE_WORDS: readonly Shape[] = ['strip', 'wide', 'desk', 'tall', 'column'];
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const shapeOr = (v: unknown): Shape | null => (SHAPE_WORDS.includes(v as Shape) ? (v as Shape) : null);

export const isScreenId = (v: unknown): v is string => typeof v === 'string' && ID.test(v);

/** `{ screens: [...] }` as the PC sends it: at most 16, each with a usable id. */
export function parseScreens(v: unknown): ScreenItem[] {
  const list = (v as { screens?: unknown } | null)?.screens;
  if (!Array.isArray(list)) return [];
  const out: ScreenItem[] = [];
  for (const x of list.slice(0, 16)) {
    const o = (x && typeof x === 'object' ? x : {}) as Record<string, unknown>;
    if (!isScreenId(o.id) || out.some((s) => s.id === o.id)) continue;
    out.push({
      id: o.id,
      name: typeof o.name === 'string' && o.name ? o.name.slice(0, 40) : 'Screen',
      about: '',
      shape: shapeOr(o.shape),
      shapes: Array.isArray(o.shapes) ? SHAPE_WORDS.filter((s) => (o.shapes as unknown[]).includes(s)) : [],
      made_for: o.made_for === 'touch' || o.made_for === 'pointer' || o.made_for === 'view' ? o.made_for : null,
      pages: typeof o.pages === 'number' && o.pages >= 1 ? Math.min(8, Math.floor(o.pages)) : 1,
      own: true,
    });
  }
  return out;
}

/** Best for a device of this shape first: made for it, then arranged for it, then the rest; touch
 *  screens before others; else as given. */
export function sortScreens(items: readonly ScreenItem[], shape: Shape | null): ScreenItem[] {
  const score = (s: ScreenItem) => (shape && s.shape === shape ? 0 : shape && s.shapes.includes(shape) ? 2 : 4) + (s.made_for === 'touch' ? 0 : 1);
  return items
    .map((s, i) => ({ s, i, n: score(s) }))
    .sort((a, b) => a.n - b.n || a.i - b.i)
    .map((x) => x.s);
}

/** Made for, or arranged for, a device of this shape. */
export const fitsShape = (s: ScreenItem, shape: Shape | null): boolean => !!shape && (s.shape === shape || s.shapes.includes(shape));
