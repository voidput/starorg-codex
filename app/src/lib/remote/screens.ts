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
  /** The header row set for devices: `{ header, panel }` (headers.ts), not checked yet. */
  header(): Promise<unknown>;
  /** One of them: `{ design, panels, looks, header }`, not checked yet. */
  one(id: string): Promise<unknown>;
  /** The signals to read while a screen is open; null: none. */
  want(ids: readonly string[] | null): void;
}

/** The screen that is open, kept for this window so a reload shows it again (windowStore.ts). */
export const REMOTE_SCREEN_KEY = 'starorg.remote.screen';
/** The screen that was open last, for the mark in the list. */
export const REMOTE_SCREEN_LAST_KEY = 'starorg.remote.screen.last';
/** Which of the PC's settings this window has followed already: `<device id> <rev>`. */
export const REMOTE_SCREEN_SEEN_KEY = 'starorg.remote.screen.seen';

/** "Not now" on the offer to fill a large screen ([`offersFill`]): set once, it stays away. */
export const REMOTE_FILL_KEY = 'starorg.remote.fill.hidden';
/** The screen that offer opens (as lib/displaySets.ts `FIRST_SCREEN`; a test compares them). */
export const FILL_SCREEN = { id: 'builtin-design-dashboard', name: 'Full dashboard' } as const;
/** The narrowest window it is made to: a monitor or a large tablet lying down. */
export const FILL_MIN_WIDTH = 1200;

/**
 * Whether the Cockpit page offers a screen that fills the window without scrolling: a large
 * window lying down, on a device the PC shows screens on, where no screen was ever opened and
 * the offer was not put away.
 */
export const offersFill = (o: { on: boolean | null; last: string | null; hidden: boolean; width: number; height: number }): boolean =>
  o.on === true && o.last === null && !o.hidden && o.width >= FILL_MIN_WIDTH && o.width > o.height;

/** The theme picked on this device for the screens it shows; absent: each screen's own look. */
export const REMOTE_THEME_KEY = 'starorg.remote.theme';

/** The screen the PC set for this device; `rev` changes each time it is set, the same one too. */
export interface PcScreen {
  id: string;
  rev: number;
}

const SHAPE_WORDS: readonly Shape[] = ['strip', 'wide', 'desk', 'tall', 'column'];
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const shapeOr = (v: unknown): Shape | null => (SHAPE_WORDS.includes(v as Shape) ? (v as Shape) : null);

export const isScreenId = (v: unknown): v is string => typeof v === 'string' && ID.test(v);

export function parsePcScreen(v: unknown): PcScreen | null {
  const o = (v && typeof v === 'object' ? v : {}) as Record<string, unknown>;
  return isScreenId(o.id) && Number.isSafeInteger(o.rev) ? { id: o.id, rev: o.rev as number } : null;
}

/**
 * Which screen is open in this window, kept in its storage. A choice made on the PC is followed
 * once; after that Back or another pick here stands until the PC sets one again. A pairing of its
 * own counts from the start (`device`). Without storage it holds while the page is open.
 */
export class ScreenChoice {
  open: string | null;
  last: string | null;
  private seen: string | null;
  private storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null;
  constructor(storage: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null) {
    this.storage = storage;
    const id = (k: string) => {
      const v = this.read(k);
      return isScreenId(v) ? v : null;
    };
    this.open = id(REMOTE_SCREEN_KEY);
    this.last = id(REMOTE_SCREEN_LAST_KEY) ?? this.open;
    this.seen = this.read(REMOTE_SCREEN_SEEN_KEY);
  }
  private read(k: string): string | null {
    try {
      return this.storage?.getItem(k) ?? null;
    } catch {
      return null;
    }
  }
  private write(k: string, v: string | null) {
    try {
      if (v === null) this.storage?.removeItem(k);
      else this.storage?.setItem(k, v);
    } catch {
      /* remembered while the page is open only */
    }
  }
  /** Picked here; null: Back to the list. */
  pick(id: string | null) {
    this.open = id;
    this.write(REMOTE_SCREEN_KEY, id);
    if (id !== null && id !== this.last) {
      this.last = id;
      this.write(REMOTE_SCREEN_LAST_KEY, id);
    }
  }
  /** What the PC says now; true: a new choice, open now. */
  heard(pc: PcScreen | null, device: string): boolean {
    if (!pc) return false;
    // The id too: a restored device list can count up to a number this device has seen.
    const mark = `${device} ${pc.rev} ${pc.id}`;
    if (mark === this.seen) return false;
    this.seen = mark;
    this.write(REMOTE_SCREEN_SEEN_KEY, mark);
    this.pick(pc.id);
    return true;
  }
}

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
