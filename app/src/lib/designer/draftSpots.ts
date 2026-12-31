/**
 * What of a draft is where in its drawing: the panels and parts as the page drew them, joined with
 * what the document says of them (anchors.ts `Scene`). The drawing is `inert`, so a click lands on
 * a layer over it, and the layer asks here what lies under. Boxes are fractions of the drawing.
 *
 * The rects are read from the page; which spot a click means, and where a comment's place is drawn,
 * is pure (`spotAt`, `spotOf`; node tests in tests/draftspots.test.ts).
 */
import type { DesignCommentOn } from '../contract/designDrafts';
import { placeName, thousandths, type Place, type Scene, type ScenePanel, type ScenePart } from './anchors.ts';

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Spot extends Rect {
  key: string;
  panel: ScenePanel;
  /** Absent: the panel as a whole. */
  part?: ScenePart;
  /** The panel is behind a tab that is not open: this is its tab. */
  behind?: true;
  /** What a comment on it is about. */
  on: DesignCommentOn;
  label: string;
}

/** What the page says of one drawn part. */
export interface DrawnPart {
  kind: string;
  at: string;
  reads: string | null;
  text: string;
}

/** The document's part behind a drawn one: cases of a stack may share a place, so by its binding, then by its words. */
export function partBehind(d: DrawnPart, parts: readonly ScenePart[]): ScenePart | null {
  const here = parts.filter((p) => p.at.join(' ') === d.at && (p.kind === d.kind || d.kind === 'placeholder'));
  const text = d.text.trim();
  return here.find((p) => p.reads !== undefined && p.reads === d.reads) ?? (text ? here.find((p) => p.name.endsWith(text)) : undefined) ?? here[0] ?? null;
}

const base = (s: Scene, page: number): Pick<DesignCommentOn, 'shape' | 'page'> => ({
  ...(s.shape ? { shape: s.shape } : {}),
  ...(s.kind === 'design' || s.kind === 'overlay' ? { page: { at: page, name: s.pages[page]?.name ?? '' } } : {}),
});

export function onPanel(s: Scene, page: number, p: ScenePanel): DesignCommentOn {
  // The alerts of an overlay are no panel: a comment on them is about that place.
  if (p.ref === null) return { what: 'area', ...base(s, page), area: thousandths(p.box[0] / 1000, p.box[1] / 1000, p.box[2] / 1000, p.box[3] / 1000, 10) };
  return { what: 'panel', ...base(s, page), panel: { ref: p.ref, name: p.name, box: p.box } };
}
export const onPart = (s: Scene, page: number, p: ScenePanel, part: ScenePart): DesignCommentOn => ({ ...onPanel(s, page, p), what: 'part', part: { kind: part.kind, name: part.name, at: part.at, ...(part.reads ? { reads: part.reads } : {}) } });
export const onPage = (s: Scene, page: number): DesignCommentOn => ({ what: 'page', ...base(s, page) });
export const onArea = (s: Scene, page: number, r: Rect): DesignCommentOn => ({ what: 'area', ...base(s, page), area: thousandths(r.x, r.y, r.w, r.h, 10) });

/** The same place, wider: the part, its panel, its page, the whole draft. */
export function widened(on: DesignCommentOn, s: Scene): DesignCommentOn[] {
  const { shape, page } = on;
  const at = { ...(shape ? { shape } : {}), ...(page ? { page } : {}) };
  return [
    on,
    // A panel's own draft is the panel.
    ...(on.what === 'part' && on.panel && s.kind !== 'panel' ? [{ what: 'panel', ...at, panel: on.panel } as DesignCommentOn] : []),
    ...(page && on.what !== 'page' && on.what !== 'all' ? [{ what: 'page', ...at } as DesignCommentOn] : []),
    ...(on.what !== 'all' ? [{ what: 'all' } as DesignCommentOn] : []),
  ];
}

const cut = (r: DOMRect, f: DOMRect): Rect | null => {
  if (!f.width || !f.height) return null;
  const x = Math.max(0, (r.left - f.left) / f.width);
  const y = Math.max(0, (r.top - f.top) / f.height);
  const w = Math.min(1, (r.right - f.left) / f.width) - x;
  const h = Math.min(1, (r.bottom - f.top) / f.height) - y;
  return w > 0 && h > 0 ? { x, y, w, h } : null;
};

/** The spots of the page drawn in `frame`, each panel before its parts. */
export function readSpots(frame: HTMLElement, s: Scene, page: number): Spot[] {
  const pg = s.pages[page];
  if (!pg) return [];
  const f = frame.getBoundingClientRect();
  const boxes = s.kind === 'panel' ? [...frame.querySelectorAll<HTMLElement>('.cp')].slice(0, 1) : [...frame.querySelectorAll<HTMLElement>('[data-panel-id], [data-face-part]')];
  const out: Spot[] = [];
  for (const el of boxes) {
    const id = s.kind === 'panel' ? 'u0' : (el.dataset.panelId ?? el.dataset.facePart);
    const here = pg.panels.filter((p) => (p.tab?.place ?? p.id) === id);
    const panel = here.find((p) => (p.tab?.at ?? 0) === Number(el.dataset.tab ?? 0));
    const r = panel && cut(el.getBoundingClientRect(), f);
    if (!panel || !r) continue;
    const strip = here.length > 1 ? [...el.querySelectorAll<HTMLElement>('.dz-tab')] : [];
    const on = s.kind === 'panel' ? ({ what: 'all' } as const) : onPanel(s, page, panel);
    out.push({ key: panel.id, panel, on, label: s.kind === 'panel' ? 'The whole panel' : panel.name, ...r });
    for (const p of here) {
      const e = p === panel ? undefined : strip[p.tab!.at];
      const q = e && cut(e.getBoundingClientRect(), f);
      if (q) out.push({ key: p.id, panel: p, on: onPanel(s, page, p), label: `${p.name}, tab`, behind: true, ...q });
    }
    for (const [i, e] of [...el.querySelectorAll<HTMLElement>('.cp-el[data-at]')].entries()) {
      const part = partBehind({ kind: e.dataset.kind ?? '', at: e.dataset.at ?? '', reads: e.dataset.reads ?? null, text: e.textContent ?? '' }, panel.parts);
      const q = part && panel.ref !== null && cut(e.getBoundingClientRect(), f);
      if (!part || !q) continue;
      const about = onPart(s, page, panel, part);
      out.push({ key: `${panel.id} ${i}`, panel, part, on: about, label: s.kind === 'panel' ? part.name : placeName({ ...about, page: undefined }, s.kind), ...q });
    }
  }
  return out;
}

const area = (r: Rect) => r.w * r.h;
const holds = (r: Rect, x: number, y: number) => x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;

/** The smallest spot under a point; null: the bare page. */
export function spotAt(spots: readonly Spot[], x: number, y: number): Spot | null {
  return spots.filter((s) => holds(s, x, y)).sort((a, b) => area(a) - area(b))[0] ?? null;
}

/** Where a place is drawn; a part that is not drawn just now (another case of a switch) is its panel. */
export function spotOf(spots: readonly Spot[], p: Pick<Place, 'panel' | 'part' | 'area'>): Rect | null {
  if (p.area) return { x: p.area[0] / 1000, y: p.area[1] / 1000, w: p.area[2] / 1000, h: p.area[3] / 1000 };
  if (!p.panel) return null;
  const mine = spots.filter((s) => s.panel.id === p.panel!.id);
  const { part } = p;
  return (part && mine.find((s) => s.part && s.part.kind === part.kind && s.part.reads === part.reads && s.part.name === part.name && s.part.at.join() === part.at.join())) || mine.find((s) => !s.part) || null;
}

/** Where a mark of a round's changes is drawn (rounds.ts); one behind a tab that is not open, on the tab. */
export function spotOfMark(spots: readonly Spot[], m: { panel: string; part?: { kind: string; at: readonly number[] } }): Rect | null {
  const mine = spots.filter((s) => s.panel.id === m.panel);
  return (m.part ? mine.find((s) => s.part?.kind === m.part!.kind && s.part.at.join() === m.part!.at.join()) : mine.find((s) => !s.part)) ?? mine.find((s) => s.behind) ?? null;
}
