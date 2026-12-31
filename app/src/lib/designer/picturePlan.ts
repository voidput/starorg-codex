/**
 * What an assistant's `design_picture` is a picture of (docs/plans/specs/mcp-cockpit-designs.md):
 * the document read as an import, the page and shape asked for, the size drawn at and the size
 * given out. Pure; node tests (tests/designerpicture.test.ts). The drawing is picture.ts.
 */
import type { DesignPicture } from '../contract/designDrafts';
import type { TelemetrySignals } from '../contract/telemetry.ts';
import { SHAPE_SIZE, panelsIn, type Design } from './designs.ts';
import type { OverlayDesign } from './overlayDesigns.ts';
import { BUILTIN_LOOKS, type Look } from './look.ts';
import { walk, type Panel } from './panel.ts';
import { buildPreview } from './share.ts';
import { isShape, type Shape } from './shapes.ts';
import { panelFor, sampleValues } from './viewer.ts';

/** `PICTURE_MAX_SIDE` of the contract (a test compares them; that module needs the app's client). */
export const PICTURE_MAX_SIDE = 1280;

/** `message` is in words for the assistant. */
export class PictureError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'PictureError';
  }
}

/** `w` by `h`: drawn at; `scale`: to the picture's pixels. */
export type PicturePlan = { w: number; h: number; scale: number } & (
  | { what: 'design'; design: Design; page: number; /** The tab open in each place with several panels, 0 the first. */ tab: number; shape: Shape; looks: Readonly<Record<string, Look>>; panelOf: (ref: string) => Panel | null }
  | { what: 'overlay'; design: OverlayDesign; page: number; looks: Readonly<Record<string, Look>>; panels: Readonly<Record<string, { panel: Panel }>> }
  | { what: 'panel'; panel: Panel; look: Look }
  | { what: 'look'; look: Look }
);

/** The size drawn at brought down to `width`, and no side over the cap; never up, which only blurs. */
export function pictureScale(w: number, h: number, width: number): number {
  return Math.min(1, Math.max(1, width) / w, PICTURE_MAX_SIDE / w, PICTURE_MAX_SIDE / h);
}

/** A clock of this PC says its time zone: the picture's shows UTC, under the same name (times inside other elements: zone.ts). */
function noZone(p: Panel): Panel {
  const out = structuredClone(p) as Panel;
  for (const els of [out.elements, ...Object.values(out.shapes ?? {}).map((x) => x!.elements)])
    walk(els, '', (e) => {
      if (e.kind !== 'clock' || (e.zone ?? 'local') !== 'local') return;
      e.zone = 'utc';
      e.label ??= 'Local time';
    });
  return out;
}

/** `panels`, `looks`: the player's own and their packs', which the document may name by id. */
export function planPicture(p: DesignPicture, panels: Readonly<Record<string, { panel: Panel }>>, looks: Readonly<Record<string, Look>>): PicturePlan {
  // Dangerous buttons are drawn: nothing presses here, and the assistant should see its own layout.
  const r = buildPreview(p.document, { keepDangerous: true });
  if (!r.ok) throw new PictureError(`the app cannot read it: ${r.error}`);
  const width = Number.isFinite(p.width) ? p.width : PICTURE_MAX_SIDE;
  if (r.preview.kind === 'panel') {
    const [w, h] = r.preview.panels[0]!.panel.size.default;
    // As large as on a wide screen: 24 by 12 cells of 1920 by 1080.
    const size = { w: w * 80, h: h * 90 };
    return { what: 'panel', panel: noZone(r.preview.panels[0]!.panel), look: BUILTIN_LOOKS.hud, ...size, scale: pictureScale(size.w, size.h, width) };
  }
  if (r.preview.kind === 'look') return { what: 'look', look: r.preview.looks[0]!.look, w: 960, h: 600, scale: pictureScale(960, 600, width) };
  const page = p.page - 1;
  const theirs = Object.fromEntries(r.preview.looks.map((x) => [`l${x.index}`, x.look]));
  if (r.preview.kind === 'overlay') {
    const d = r.preview.overlay!.design;
    if (!d.pages[page]) throw new PictureError(`the overlay has ${d.pages.length} ${d.pages.length === 1 ? 'page' : 'pages'}`);
    const used = d.pages[page].parts.flatMap((x) => (x.panel ? [x.panel] : []));
    const mine = new Map(r.preview.panels.map((x) => [`u${x.index}`, x.panel]));
    const all = Object.fromEntries(used.flatMap((ref) => {
      const x = mine.get(ref) ?? panelFor(ref, panels);
      return x ? [[ref, { panel: noZone(x) }]] : [];
    }));
    return { what: 'overlay', design: d, page, looks: { ...looks, ...theirs }, panels: all, w: d.w, h: d.h, scale: pictureScale(d.w, d.h, width) };
  }
  const design = r.preview.design!.design;
  if (!design.pages[page]) throw new PictureError(`the design has ${design.pages.length} ${design.pages.length === 1 ? 'page' : 'pages'}`);
  const tab = (p.tab ?? 1) - 1;
  const most = Math.max(1, ...design.pages[page].panels.map((x) => panelsIn(x).length));
  if (tab >= most) throw new PictureError(most === 1 ? `page ${p.page} has no place with tabs` : `page ${p.page} has ${most} tabs in one place at most`);
  if (p.shape !== null && !isShape(p.shape)) throw new PictureError('not a screen shape');
  const shape = p.shape ?? design.hints.shape;
  const [w, h] = SHAPE_SIZE[shape];
  const own = new Map(r.preview.panels.map((x) => [`u${x.index}`, x.panel]));
  const drawn = new Map<string, Panel | null>();
  const panelOf = (ref: string) => {
    if (!drawn.has(ref)) {
      const x = own.get(ref) ?? panelFor(ref, panels);
      drawn.set(ref, x ? noZone(x) : null);
    }
    return drawn.get(ref)!;
  };
  return { what: 'design', design, page, tab, shape, panelOf, looks: { ...looks, ...theirs }, w, h, scale: pictureScale(w, h, width) };
}

/** The app's rules without fonts, imports and anything that names a file or an address: the picture loads nothing. */
export function cssForPicture(css: string): string {
  return css.replace(/@import[^;]*;/g, '').replace(/url\(\s*(?!["']?(?:data:|#))(?:"[^"]*"|'[^']*'|[^)]*)\)/g, 'none');
}

/**
 * The made-up values of a picture. It goes to the assistant, so without a plugin's: what a private
 * plugin declares (its state words) is its maker's text. Its parts read "Not shown here".
 */
export function pictureSample(): TelemetrySignals {
  const { plugin_values: _own, ...s } = sampleValues('ship', 40);
  return s;
}
