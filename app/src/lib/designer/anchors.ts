/**
 * How the player's comment stays with its part across an assistant's rounds
 * (docs/plans/specs/mcp-cockpit-designs.md, "How a comment stays with its part"). Panels and
 * elements have no lasting ids, and a draft's refs are places in a list, so the place in a comment
 * is never rewritten: `locate` looks it up afresh in the round on the screen, and the same round
 * always gives the same result.
 *
 * - `sceneOf`: what a round holds, page by page, with the document's own refs.
 * - `locate`: where a comment's place is in it, and whether that is sure; null: gone.
 * - `placeName` / `goneWords`: the place in words.
 *
 * Pure; node tests (tests/draftanchors.test.ts).
 */
import type { DesignCommentOn, DesignDraftKind } from '../contract/designDrafts';
import { GRID_COLS } from '../cockpit/grid.ts';
import { PAGE_ROWS, panelsIn, rangesFor, shapeArrangement } from './designs.ts';
import { elementName } from './editor.ts';
import { walk, type Element, type Panel } from './panel.ts';
import type { ImportPreview } from './share.ts';
import type { Shape } from './shapes.ts';

export type Box = [number, number, number, number];

export interface ScenePart {
  /** As the document says it, one this build does not know too. */
  kind: string;
  name: string;
  at: Box;
  /** The one signal or action it is bound to. */
  reads?: string;
}

export interface ScenePanel {
  /** Its own id on the page: two may be the same panel. A tab after the first has its number after it. */
  id: string;
  /** Behind a tab: the place that holds it, and which of its tabs it is (0 the first). */
  tab?: { place: string; at: number };
  /** The document's ref (`u0`), a ready-made panel's id; null: the alerts part of an overlay. */
  ref: string | null;
  name: string;
  /** In thousandths of the page. */
  box: Box;
  parts: ScenePart[];
}

export interface ScenePage {
  name: string;
  panels: ScenePanel[];
}

export interface Scene {
  kind: DesignDraftKind;
  /** The arrangement drawn, for a design. */
  shape?: Shape;
  /** One without a name for a panel's own draft; none for a look. */
  pages: ScenePage[];
}

/** Longest name a comment keeps (`MAX_PLACE_NAME` of the contract; a test compares them). */
export const MAX_NAME_KEPT = 60;
/** A name as a comment keeps it, so that both sides of a comparison are cut the same. */
export const keptName = (s: string): string => [...s.replace(/\s+/g, ' ').trim()].slice(0, MAX_NAME_KEPT).join('').trim();

const NAME = /^[A-Za-z0-9_.-]{1,64}$/;

function partOf(e: Element): ScenePart {
  const o = e as unknown as { signal?: unknown; action?: unknown; wanted?: unknown };
  const reads = [o.signal, o.action].find((x): x is string => typeof x === 'string' && NAME.test(x));
  return { kind: e.kind === 'placeholder' ? String(o.wanted) : e.kind, name: keptName(elementName(e)), at: [...e.at] as Box, ...(reads ? { reads } : {}) };
}

/** Every element of a panel, in all its arrangements and cases, each once. */
export function partsOfPanel(p: Panel): ScenePart[] {
  const out = new Map<string, ScenePart>();
  for (const els of [p.elements, ...Object.values(p.shapes ?? {}).map((x) => x!.elements)])
    walk(els, '', (e) => {
      if (e.kind === 'stack') return;
      const x = partOf(e);
      const k = JSON.stringify([x.kind, x.name, x.at, x.reads]);
      if (!out.has(k)) out.set(k, x);
    });
  return [...out.values()];
}

const WHOLE = 1000;
/** A box in fractions of its page as whole thousandths inside it, no side under `least`. */
export function thousandths(x: number, y: number, w: number, h: number, least = 1): Box {
  const side = (a: number, len: number): [number, number] => {
    const from = Math.max(0, Math.min(WHOLE - least, Math.round(a * WHOLE)));
    const to = Math.max(from + least, Math.min(WHOLE, Math.round((a + len) * WHOLE)));
    return [from, to - from];
  };
  const [bx, bw] = side(x, w);
  const [by, bh] = side(y, h);
  return [bx, by, bw, bh];
}

/** `panelOf`: a panel the document names but does not carry (a ready-made one, one of the player's). */
export function sceneOf(kind: DesignDraftKind, p: ImportPreview, panelOf: (ref: string) => Panel | null): Scene {
  const own = new Map(p.panels.map((x) => [`u${x.index}`, x.panel]));
  const get = (ref: string) => own.get(ref) ?? panelOf(ref);
  const made = (id: string, ref: string, box: Box): ScenePanel => {
    const panel = get(ref);
    return { id, ref, name: keptName(panel?.name ?? ref), box, parts: panel ? partsOfPanel(panel) : [] };
  };
  if (kind === 'design' && p.design) {
    const d = p.design.design;
    const shape = d.hints.shape;
    return {
      kind,
      shape,
      pages: d.pages.map((pg) => {
        const refs = new Map(pg.panels.map((x) => [x.id, panelsIn(x)]));
        const items = shapeArrangement(pg, shape, rangesFor(pg, (ref) => get(ref)?.size ?? null)).items;
        return {
          name: keptName(pg.name),
          panels: items.flatMap((it) => {
            const box = thousandths(it.x / GRID_COLS, it.y / PAGE_ROWS, it.w / GRID_COLS, it.h / PAGE_ROWS);
            const tabs = refs.get(it.p) ?? [''];
            if (tabs.length < 2) return [made(it.p, tabs[0]!, box)];
            return tabs.map((ref, at) => ({ ...made(at ? `${it.p}/${at}` : it.p, ref, box), tab: { place: it.p, at } }));
          }),
        };
      }),
    };
  }
  if (kind === 'overlay' && p.overlay)
    return {
      kind,
      pages: p.overlay.design.pages.map((pg) => ({
        name: keptName(pg.name),
        panels: pg.parts.map((x) => (x.panel ? made(x.id, x.panel, thousandths(x.x, x.y, x.w, x.h)) : { id: x.id, ref: null, name: 'Alerts in words', box: thousandths(x.x, x.y, x.w, x.h), parts: [] })),
      })),
    };
  const first = kind === 'panel' ? p.panels[0] : undefined;
  return { kind, pages: first ? [{ name: '', panels: [made('u0', 'u0', [0, 0, WHOLE, WHOLE])] }] : [] };
}

/** Where a comment's place is now. */
export interface Place {
  /** Its index; null: the whole draft. */
  page: number | null;
  panel?: ScenePanel;
  part?: ScenePart;
  area?: Box;
  /** It went to another page than the comment's: that page's name. */
  movedTo?: string;
  /** What is there now may be another one than the comment's. */
  perhaps?: true;
}

const middle = (b: Box) => [b[0] + b[2] / 2, b[1] + b[3] / 2] as const;
const far = (a: Box, b: Box) => {
  const [ax, ay] = middle(a);
  const [bx, by] = middle(b);
  return (ax - bx) ** 2 + (ay - by) ** 2;
};
const nearest = <T>(xs: readonly T[], box: Box, of: (x: T) => Box): T | undefined => [...xs].sort((a, b) => far(of(a), box) - far(of(b), box))[0];
const sameBox = (a: Box, b: Box) => a.every((v, i) => v === b[i]);
/** The part both boxes share, of the smaller one. */
function overlap(a: Box, b: Box): number {
  const w = Math.min(a[0] + a[2], b[0] + b[2]) - Math.max(a[0], b[0]);
  const h = Math.min(a[1] + a[3], b[1] + b[3]) - Math.max(a[1], b[1]);
  return w > 0 && h > 0 ? (w * h) / Math.min(a[2] * a[3], b[2] * b[3]) : 0;
}

/** The page of a comment: by name, and only when no page has it by place. */
function pageOf(at: { at: number; name: string }, pages: readonly ScenePage[]): number {
  const name = keptName(at.name);
  const named = pages.flatMap((p, i) => (p.name === name ? [i] : []));
  if (named.length === 1) return named[0]!;
  if (named.length) return named.includes(at.at) ? at.at : -1;
  return pages[at.at] ? at.at : -1;
}

interface Found<T> {
  x: T;
  /** It may be another one: said so, and never marked as if it were sure. */
  perhaps: boolean;
}

/**
 * Which of the ones there are now (`now`, alike in name or binding) is the one the comment was on.
 * `then`: the ones alike in the comment's own round, `null` when that round is not known any more.
 * Of fewer than there were one was taken away, and the nearest to the comment may be its neighbour,
 * also at its very place: only the page's own id (`id`) makes that sure, else it is none, or perhaps.
 */
function same<T>(now: readonly T[], then: readonly T[] | null, box: Box, of: (x: T) => Box, id?: (x: T) => string): Found<T> | null {
  const x = nearest(now, box, of);
  if (!x) return null;
  const there = sameBox(of(x), box);
  if (!then) return { x, perhaps: !there };
  if (now.length >= then.length) return { x, perhaps: false };
  const was = nearest(then, box, of)!;
  const itsId = !!id && id(x) === id(was);
  if (there) return { x, perhaps: !itsId };
  return nearest(then, of(x), of) === was || itsId ? { x, perhaps: true } : null;
}

/** `old`: the parts of its panel in the comment's round, when that is known. */
function partIn(want: NonNullable<DesignCommentOn['part']>, parts: readonly ScenePart[], old: readonly ScenePart[] | null): Found<ScenePart> | null {
  const name = keptName(want.name);
  const at = (x: ScenePart) => x.at;
  const alike = [
    (x: ScenePart) => x.kind === want.kind && x.reads === want.reads && x.name === name,
    ...(want.reads === undefined ? [] : [(x: ScenePart) => x.kind === want.kind && x.reads === want.reads]),
    (x: ScenePart) => x.kind === want.kind && x.name === name,
  ];
  for (const is of alike) {
    const r = same(parts.filter(is), old?.filter(is) ?? null, want.at, at);
    if (r) return r;
  }
  // Another reading under another name in the same spot: the part changed, or it is another one. Not
  // one that stood there before.
  const before = (x: ScenePart) => !!old?.some((o) => o.kind === x.kind && o.name === x.name && o.reads === x.reads && sameBox(o.at, x.at));
  const x = nearest(parts.filter((p) => p.kind === want.kind && overlap(p.at, want.at) >= 0.5 && !before(p)), want.at, at);
  return x ? { x, perhaps: true } : null;
}

/**
 * Where `on` is in this round; null: it is not there any more. `was`: the round the comment was made
 * on, which says how many alike there were; without it only what did not move is sure.
 */
export function locate(on: DesignCommentOn, s: Scene, was: Scene | null = null): Place | null {
  if (on.what === 'all') return { page: null };
  const page = on.page ? pageOf(on.page, s.pages) : s.pages.length ? 0 : -1;
  if (on.what === 'page') return page >= 0 ? { page } : null;
  if (on.what === 'area') return page >= 0 && on.area && (!on.shape || on.shape === s.shape) ? { page, area: on.area } : null;
  const want = on.panel;
  if (!want) return null;
  const name = keptName(want.name);
  const box = (x: ScenePanel) => x.box;
  const named = (x: ScenePanel) => x.ref !== null && x.name === name;
  const here = s.pages[page]?.panels ?? [];
  const oldPage = was ? (on.page ? pageOf(on.page, was.pages) : 0) : -1;
  const old = was ? (was.pages[oldPage]?.panels ?? []) : null;
  const oldNamed = old?.filter(named) ?? null;
  let at = page;
  let found: Found<ScenePanel> | null;
  // A panel's own draft is that one panel, whatever it is called now.
  if (s.kind === 'panel') found = here[0] ? { x: here[0], perhaps: false } : null;
  else {
    found = same(here.filter(named), oldNamed, want.box, box, (x) => x.id);
    if (!found) {
      // Renamed: by its place in the file and what it holds, and not one that was there under that name.
      const holds = (x: ScenePanel) => (on.part ? x.parts.some((p) => p.kind === on.part!.kind && p.reads === on.part!.reads) : sameBox(x.box, want.box));
      const x = here.find((p) => p.ref === want.ref && p.name !== name && holds(p) && !old?.some((o) => o.name === p.name));
      // What it reads says that it is the one; a place alone does not.
      if (x) found = { x, perhaps: on.part?.reads === undefined };
    }
    if (!found && !here.some(named)) {
      const on2 = (pages: readonly ScenePage[], but: number) => pages.flatMap((pg, i) => (i === but ? [] : pg.panels.filter(named).map((x) => ({ x, i }))));
      const others = on2(s.pages, page);
      if (others.length !== 1) return null;
      // One that was on that page all along did not come from here.
      if (was && on2(was.pages, oldPage).length) return null;
      found = { x: others[0]!.x, perhaps: false };
      at = others[0]!.i;
    }
  }
  if (!found) return null;
  const panel = found.x;
  const moved = at === page ? {} : { movedTo: s.pages[at]!.name };
  const sure = (perhaps: boolean) => (perhaps ? { perhaps: true as const } : {});
  if (on.what === 'panel') return { page: at, panel, ...moved, ...sure(found.perhaps) };
  const oldPanel = was?.kind === 'panel' ? old?.[0] : nearest(oldNamed ?? [], want.box, box);
  const part = on.part && partIn(on.part, panel.parts, oldPanel?.parts ?? null);
  return part ? { page: at, panel, part: part.x, ...moved, ...sure(found.perhaps || part.perhaps) } : null;
}

/** "Gauge: Speed in Flight data, page Combat". */
export function placeName(on: DesignCommentOn, kind: DesignDraftKind): string {
  const name = on.page?.name ?? '';
  // Many pages are simply called "Page 1".
  const page = !name || /^page\b/i.test(name) ? name : `page ${name}`;
  const of = (s: string) => (page ? `${s}, ${page}` : s);
  if (on.what === 'all') return `The whole ${KIND_WORD[kind]}`;
  if (on.what === 'page') return page ? page[0]!.toUpperCase() + page.slice(1) : 'A page';
  if (on.what === 'panel') return of(on.panel?.name ?? 'A panel');
  if (on.what === 'part') return of(kind === 'panel' ? (on.part?.name ?? 'A part') : `${on.part?.name ?? 'A part'} in ${on.panel?.name ?? 'a panel'}`);
  return of('An area');
}

export const KIND_WORD: Readonly<Record<DesignDraftKind, string>> = { design: 'design', panel: 'panel', look: 'look', overlay: 'overlay' };

export const goneWords = (on: DesignCommentOn, round: number): string => `This ${on.what === 'all' ? 'draft' : on.what} is not in version ${round}.`;

export const perhapsWords = (round: number): string => `Perhaps this one: it has changed since version ${round}.`;
