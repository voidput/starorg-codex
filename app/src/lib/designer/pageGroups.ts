/**
 * Page groups (docs/plans/specs/cockpit-controls.md): a page can belong under another, one level
 * deep, and a page of the top level can be shared, "always one press away".
 *
 * - `pageRow`: the tabs shown beside a page. On the top level the situation pages, then the shared
 *   ones; inside a group its pages (the shared ones after them), with Back to the page above.
 * - `PageView`: the page shown. A shared page the player opened lies over the page that follows
 *   what they do, which goes on following behind it: Back lands on the page for what they do now.
 *   It never lies over itself. On a screen without page controls (`loose`: view only, with page
 *   logic on) nothing could take it away again, so there it goes when what the player does changes,
 *   and it is not there again after a restart.
 * - `overview`: every page by group, for the page overview.
 * - The editor's changes: put a page under another, take it out, share it, move it.
 *
 * A design without groups and shared pages has the row, the order and the following it always had.
 * Pure; node tests (tests/pagegroups.test.ts).
 */
import type { Design, DesignPage } from './designs.ts';
import { followStep, matching, pickPage, resumeFollow, startFollow, type FollowState, type PageLogic } from './pageLogic.ts';
import type { RuleValues } from './rules.ts';

/** What of a page its place among the others needs. */
export type GroupPage = Pick<DesignPage, 'id' | 'name' | 'parent' | 'shared'>;

const byId = (pages: readonly GroupPage[], id: string): GroupPage | undefined => pages.find((p) => p.id === id);
export const parentOf = (pages: readonly GroupPage[], id: string): string | null => byId(pages, id)?.parent ?? null;
/** The pages under one, in order. */
export const under = (pages: readonly GroupPage[], id: string): string[] => pages.filter((p) => p.parent === id).map((p) => p.id);
/** The top level in the row's order: the situation pages, then the shared ones. */
const top = (pages: readonly GroupPage[]): GroupPage[] => {
  const all = pages.filter((p) => p.parent === undefined);
  return [...all.filter((p) => !p.shared), ...all.filter((p) => p.shared)];
};

export interface PageRow {
  /** The page above, inside a group. */
  parent: string | null;
  /** What next, previous and a swipe go through. */
  order: string[];
  /** The tabs: the same, inside a group with the shared pages after them. */
  tabs: string[];
  /** Those of the tabs that are always there. */
  shared: ReadonlySet<string>;
}

export function pageRow(pages: readonly GroupPage[], id: string): PageRow {
  const parent = parentOf(pages, id);
  const tops = top(pages);
  const shared = tops.filter((p) => p.shared && p.id !== parent).map((p) => p.id);
  const order = parent === null ? tops.map((p) => p.id) : under(pages, parent);
  return { parent, order, tabs: parent === null ? order : [...order, ...shared], shared: new Set(shared) };
}

/** Stays until the player leaves it: a shared page, and one under a shared page. */
export function stays(pages: readonly GroupPage[], id: string): boolean {
  const p = byId(pages, id);
  return !!(p?.parent === undefined ? p : byId(pages, p.parent))?.shared;
}

// ---- The page shown ---------------------------------------------------------------------------------

export interface PageView {
  /** The page for what the player does, followed or picked. */
  follow: FollowState;
  /** A page that `stays`, opened by the player over it; never the one it shows itself. */
  over: string | null;
  /** On a `loose` screen: what the player was doing (`matching`) when `over` was first seen there. */
  during?: number;
}

/** The view with `over` over it, or with none when that is the page followed anyway. */
const withOver = (follow: FollowState, over: string | null): PageView => ({ follow, over: over === follow.shown ? null : over });

/** `saved`: the page this window showed last. `loose`: see above. */
export function startView(pages: readonly GroupPage[], saved: string, loose = false): PageView {
  return stays(pages, saved) ? withOver(startFollow(top(pages)[0]!.id), loose ? null : saved) : { follow: startFollow(saved), over: null };
}

export function shownPage(v: PageView, pages: readonly GroupPage[]): string {
  return v.over !== null && byId(pages, v.over) ? v.over : v.follow.shown;
}

/** One step of the following behind whatever lies over it (pageLogic.ts `followStep`). */
export function stepView(v: PageView, l: PageLogic, values: RuleValues, pages: readonly string[], now: number, loose = false): PageView {
  const follow = followStep(v.follow, l, values, pages, now);
  let { over } = withOver(follow, v.over !== null && pages.includes(v.over) ? v.over : null);
  let during: number | undefined;
  if (over !== null && loose) {
    const doing = matching(l, values);
    during = v.during ?? doing;
    // Not before the page for it is there: what is behind would show for the wait.
    if (during !== doing && !follow.pending) over = null;
  }
  if (follow === v.follow && over === v.over && (over === null || during === v.during)) return v;
  return { follow, over, ...(over !== null && during !== undefined ? { during } : {}) };
}

/** A page the player opened: by its tab, a key, the overview or a swipe. */
export function openPage(v: PageView, pages: readonly GroupPage[], id: string, l: PageLogic | undefined, values: RuleValues): PageView {
  if (stays(pages, id)) return withOver(v.follow, id);
  return { follow: l ? pickPage(v.follow, id, l, values) : { ...v.follow, shown: id }, over: null };
}

/** Where Back goes: the page above, or the one behind a shared page; null: nowhere. */
export function backTo(v: PageView, pages: readonly GroupPage[]): string | null {
  const shown = shownPage(v, pages);
  return parentOf(pages, shown) ?? (shown === v.over && shown !== v.follow.shown ? v.follow.shown : null);
}

export function goBack(v: PageView, pages: readonly GroupPage[], l: PageLogic | undefined, values: RuleValues): PageView {
  const parent = parentOf(pages, shownPage(v, pages));
  if (parent !== null) return openPage(v, pages, parent, l, values);
  return v.over === null ? v : { follow: v.follow, over: null };
}

/** "Follow again": what lies over it goes, and so does the pause. */
export const followAgain = (v: PageView): PageView => ({ follow: resumeFollow(v.follow), over: null });
/** Not on the page for what the player does, because they opened another. */
export const isPaused = (v: PageView): boolean => v.over !== null || !!v.follow.paused;

// ---- The row's room ---------------------------------------------------------------------------------

/**
 * Which tabs fit `room` px, in their order: the one shown first, then the `keep` ones (the shared
 * pages), then the others from the front. Nothing is squeezed: the rest is in the overview.
 */
export function fitTabs(widths: readonly number[], gap: number, room: number, shown: number, keep: readonly number[] = []): number[] {
  const all = widths.map((_, i) => i);
  const sum = (is: readonly number[]) => is.reduce((n, i) => n + widths[i]!, 0) + gap * Math.max(0, is.length - 1);
  if (sum(all) <= room) return all;
  const out: number[] = [];
  for (const i of [...new Set([shown, ...keep, ...all])]) {
    if (!(i in widths)) continue;
    if (out.length && sum([...out, i]) > room) break;
    out.push(i);
  }
  return out.sort((a, b) => a - b);
}

// ---- The overview -----------------------------------------------------------------------------------

export interface OverviewPart {
  /** The page the others are under; null: pages with none under them. */
  head: string | null;
  shared: boolean;
  /** The head is the first. */
  pages: string[];
}

/** Every page once: each group on its own, pages without one together, the shared ones last. */
export function overview(pages: readonly GroupPage[]): OverviewPart[] {
  const out: OverviewPart[] = [];
  for (const p of top(pages)) {
    const below = under(pages, p.id);
    const last = out.at(-1);
    if (below.length) out.push({ head: p.id, shared: !!p.shared, pages: [p.id, ...below] });
    else if (last && last.head === null && last.shared === !!p.shared) last.pages.push(p.id);
    else out.push({ head: null, shared: !!p.shared, pages: [p.id] });
  }
  return out;
}

/** A page's name with the one above it: "Flight: Targets". */
export function pageWords(pages: readonly GroupPage[], id: string): string {
  const p = byId(pages, id);
  const above = p?.parent !== undefined ? byId(pages, p.parent) : undefined;
  return above ? `${above.name}: ${p!.name}` : (p?.name ?? '');
}

// ---- Changes in the editor --------------------------------------------------------------------------

/** A page with its fields in the parser's order, so that a page changed and changed back is the same text. */
function tidy(p: DesignPage): DesignPage {
  const { id, name, look, parent, shared, panels, forms } = p;
  return { id, name, panels, forms, ...(look !== undefined ? { look } : {}), ...(parent !== undefined ? { parent } : {}), ...(shared ? { shared } : {}) };
}

/** The pages as the editor lists them: each of the top level as it is in the file, those under it after it. */
export function outline(pages: readonly GroupPage[]): { index: number; depth: 0 | 1 }[] {
  const at = (id: string) => pages.findIndex((p) => p.id === id);
  return pages.flatMap((p, index) => (p.parent !== undefined ? [] : [{ index, depth: 0 as const }, ...under(pages, p.id).map((id) => ({ index: at(id), depth: 1 as const }))]));
}

/** The pages `id` can go under: of the top level, not itself. None when it has pages under it. */
export function possibleParents(pages: readonly GroupPage[], id: string): GroupPage[] {
  return under(pages, id).length ? [] : pages.filter((p) => p.parent === undefined && p.id !== id);
}

const inOutline = (d: Design): Design => ({ ...d, pages: outline(d.pages).map((o) => d.pages[o.index]!) });

/** The page put under another, after those there already, or (null) back on the top level, after its old group. Null: it cannot go there. */
export function setParent(d: Design, id: string, parent: string | null): Design | null {
  const p = d.pages.find((x) => x.id === id);
  if (!p || (p.parent ?? null) === parent) return null;
  if (parent !== null && !possibleParents(d.pages, id).some((x) => x.id === parent)) return null;
  const { parent: from, shared: _s, ...rest } = p;
  const pages = d.pages.filter((x) => x.id !== id);
  const beside = parent ?? from!;
  const after = pages.reduce((k, x, i) => (x.id === beside || x.parent === beside ? i : k), -1);
  pages.splice(after + 1, 0, tidy(parent === null ? rest : { ...rest, parent }));
  return inOutline({ ...d, pages });
}

/** "Always one press away", for a page of the top level. */
export function setShared(d: Design, id: string, on: boolean): Design | null {
  const p = d.pages.find((x) => x.id === id);
  if (!p || p.parent !== undefined || !!p.shared === on) return null;
  const { shared: _s, ...rest } = p;
  return { ...d, pages: d.pages.map((x) => (x === p ? tidy(on ? { ...rest, shared: true } : rest) : x)) };
}

/** The pages a page is moved among: its group's, or the top level's of its sort. */
export function peers(pages: readonly GroupPage[], id: string): string[] {
  const p = byId(pages, id);
  return p ? pages.filter((x) => x.parent === p.parent && !!x.shared === !!p.shared).map((x) => x.id) : [];
}

/** The page one place earlier (-1) or later (1) among its peers, with the pages under it. */
export function shiftPage(d: Design, id: string, by: -1 | 1): Design | null {
  const list = peers(d.pages, id);
  const other = list[list.indexOf(id) + by];
  if (!list.includes(id) || other === undefined) return null;
  const [a, b] = [d.pages.findIndex((p) => p.id === id), d.pages.findIndex((p) => p.id === other)];
  const pages = [...d.pages];
  [pages[a], pages[b]] = [pages[b]!, pages[a]!];
  return inOutline({ ...d, pages });
}
