/**
 * The wheel menu (docs/plans/specs/cockpit-controls.md): a wheel whose slices are a game action, a
 * page of the design, the page overview or Back, or a further ring of slices. Its own kind
 * (`wheel_menu`), so an older version shows a placeholder where it would drop a slice it cannot read.
 *
 * Here: reading and cleaning one, walking every slice of every ring (what an import lists and strips,
 * what a device or a check may see), the editor's changes, and which slices a ring shows in the room
 * it has (never under a 44 px touch while "More" can help). Shapes and hit test are wheel.ts's.
 * Importing this file is what makes panel.ts read the kind (wheelHook.ts). Pure; node tests
 * (tests/wheelmenu.test.ts).
 */
import { MAX_LABEL, MAX_NAME, MAX_SLICES, MIN_SLICES, SLICE_GOES, actionEntry, actionOf, dangerousGoes, enabled, flag, icon, issue, items, own, rule, text, type ButtonEntry, type Choice, type Ctx, type ElOpts, type GroupSlice, type IconName, type PageSlice, type Raw, type Slice, type WheelMenuEl } from './panel.ts';
import { aboutAction, sliceName } from './keys.ts';
import { humanName } from '../telemetry.ts';
import type { Rule } from './rules.ts';
import { KEY_TOUCH, flatTouch, ringHub, ringTouch, wheelFace, wheelForm, wheelTouch, wheelUnrolled, type WheelForm, type WheelName } from './wheel.ts';
import { wheelHook } from './wheelHook.ts';

/** Rings below the first, and slices of all rings together. */
export const MENU_DEPTH = 2;
export const MENU_SLICES = 64;

export const isGroup = (s: Slice): s is GroupSlice => 'items' in s;
export const isAction = (s: Slice): s is Choice => 'action' in s;
export const isPage = (s: Slice): s is PageSlice => 'page' in s || 'go' in s;

/** Every slice of every ring, each with its path (`items.2.items.0`) and how deep its ring lies. */
export function walkSlices(list: readonly Slice[], visit: (s: Slice, path: string, depth: number) => void, path = 'items', depth = 0): void {
  list.forEach((s, i) => {
    visit(s, `${path}.${i}`, depth);
    if (isGroup(s)) walkSlices(s.items, visit, `${path}.${i}.items`, depth + 1);
  });
}
export function countSlices(list: readonly Slice[]): number {
  let n = 0;
  walkSlices(list, () => n++);
  return n;
}
/** Rings below this slice: 0 for one that opens nothing. */
export const ringsUnder = (s: Slice): number => (isGroup(s) ? 1 + Math.max(0, ...s.items.map(ringsUnder)) : 0);

// ---- Reading ----------------------------------------------------------------------------------------

const KINDS = ['action', 'page', 'go', 'items'] as const;

function readRing(o: Raw, path: string, depth: number, left: { n: number }, ctx: Ctx, opts: ElOpts): Slice[] {
  return items<Slice>(o, 'items', MAX_SLICES, path, ctx, (io, p) => {
    if (left.n <= 0) {
      issue(ctx, { path: p, code: 'too_many', detail: `${MENU_SLICES} slices` });
      return null;
    }
    const label = text(io, 'label', MAX_LABEL, p, ctx);
    if (!label) issue(ctx, { path: `${p}.label`, code: 'bad_value' });
    const does = KINDS.filter((k) => own(io, k) !== undefined);
    // Exactly one thing: a slice that says two would do one of them unseen.
    if (does.length !== 1) issue(ctx, { path: p, code: 'bad_value', detail: does.length ? 'it does more than one thing' : 'it does nothing' });
    if (!label || does.length !== 1) return null;
    if (does[0] !== 'action' && own(io, 'when') !== undefined) issue(ctx, { path: `${p}.when`, code: 'bad_value', detail: 'only beside an action' });
    const ic = icon(io, p, ctx);
    const face = { label, ...(ic ? { icon: ic } : {}) };
    left.n -= 1;
    const back = () => {
      left.n += 1;
      return null;
    };
    switch (does[0]!) {
      case 'action': {
        const action = actionOf(io, 'action', p, ctx);
        const when = own(io, 'when') === undefined ? undefined : rule(own(io, 'when'), `${p}.when`, ctx);
        if (!action || when === null || dangerousGoes(action, label, p, ctx, opts)) return back();
        // Key order as a wheel's slice has it.
        return { label, action, ...(when ? { when } : {}), ...(ic ? { icon: ic } : {}) };
      }
      case 'page': {
        const page = text(io, 'page', MAX_NAME, p, ctx);
        if (!page) issue(ctx, { path: `${p}.page`, code: 'bad_value' });
        return page ? { ...face, page } : back();
      }
      case 'go': {
        const go = SLICE_GOES.find((x) => x === own(io, 'go'));
        if (!go) issue(ctx, { path: `${p}.go`, code: 'bad_value' });
        return go ? { ...face, go } : back();
      }
      case 'items': {
        if (depth >= MENU_DEPTH) {
          issue(ctx, { path: p, code: 'too_deep' });
          return back();
        }
        const list = readRing(io, p, depth + 1, left, ctx, opts);
        // A group whose slices all went (a stripped import) opens nothing: it goes too.
        if (!list.length) issue(ctx, { path: `${p}.items`, code: 'bad_value' });
        return list.length ? { ...face, items: list } : back();
      }
    }
  });
}

function read(o: Raw, path: string, ctx: Ctx, opts: ElOpts): Omit<WheelMenuEl, 'at'> | null {
  const list = readRing(o, path, 0, { n: MENU_SLICES }, ctx, opts);
  if (list.length < MIN_SLICES) {
    issue(ctx, { path: `${path}.items`, code: 'bad_value' });
    return null;
  }
  const label = text(o, 'label', MAX_LABEL, path, ctx);
  const on = enabled(o, path, ctx);
  const drag = flag(o, 'drag', path, ctx);
  return { kind: 'wheel_menu', items: list, ...(label ? { label } : {}), ...(on ? { enabled: on } : {}), ...(drag === undefined ? {} : { drag }) };
}

function actions(e: WheelMenuEl, path: string, dangerous: readonly string[]): ButtonEntry[] {
  const out: ButtonEntry[] = [];
  walkSlices(e.items, (s, p) => isAction(s) && out.push(actionEntry(s.action, s.label, `${path}.${p}`, dangerous)));
  return out;
}

function rules(e: WheelMenuEl): Rule[] {
  const out: Rule[] = [];
  walkSlices(e.items, (s) => isAction(s) && s.when && out.push(s.when));
  if (e.enabled) out.push(e.enabled.when);
  return out;
}

// ---- The pages of the design ----------------------------------------------------------------------------

/** What of a page its slice needs (keys.ts `PageNav.pages`). */
export interface MenuPage {
  name: string;
  id?: string;
  parent?: string;
  shared?: boolean;
}
/** A slice made for a page of the design: it opens that one, whatever its name. Never stored. */
export type PlacedPage = { label: string; page: string; at: number };
export const placedAt = (s: Slice): number | undefined => (s as Partial<PlacedPage>).at;

/** The pages a picture of the wheel shows, where there is no design. */
export const SAMPLE_PAGES: readonly MenuPage[] = [
  { id: 'a', name: 'Flight' }, { id: 'b', name: 'Combat' }, { id: 'c', name: 'Guns', parent: 'b' }, { id: 'd', name: 'Shields', parent: 'b' }, { id: 'e', name: 'Quantum' }, { id: 'f', name: 'On foot' }, { id: 'g', name: 'Missions', shared: true },
];

/** The top level as the tabs have it, the shared pages last; a page with pages under it is a group of itself and them. */
function pageSlices(pages: readonly MenuPage[], deeper: boolean): Slice[] {
  const one = (at: number): Slice => ({ label: pages[at]!.name, page: pages[at]!.name, at }) as PlacedPage;
  const top = pages.flatMap((p, i) => (p.parent === undefined ? [i] : []));
  return [...top.filter((i) => !pages[i]!.shared), ...top.filter((i) => pages[i]!.shared)].flatMap((i): Slice[] => {
    const under = pages.flatMap((p, k) => (p.parent !== undefined && p.parent === pages[i]!.id ? [k] : []));
    if (!under.length) return [one(i)];
    // In the deepest ring there is no further one: its pages follow it.
    return deeper ? [{ label: pages[i]!.name, items: [one(i), ...under.map(one)] }] : [one(i), ...under.map(one)];
  });
}
/**
 * The slices as shown: `go: 'pages'` gives way to a slice for every page. Once in a wheel, so a ring
 * holds a design's pages and 11 more at the most; a further one stays a slice, for the overview.
 */
export function withPages(list: readonly Slice[], pages: readonly MenuPage[]): readonly Slice[] {
  let left = pages.length > 0;
  const ring = (l: readonly Slice[], depth: number): Slice[] =>
    l.flatMap((s): Slice[] => {
      if (isGroup(s)) return [{ ...s, items: ring(s.items, depth + 1) }];
      if (!left || !('go' in s) || s.go !== 'pages') return [s];
      left = false;
      return pageSlices(pages, depth < MENU_DEPTH);
    });
  return ring(list, 0);
}

// ---- What a ring shows --------------------------------------------------------------------------------

/** The icon of a slice without one of its own. */
export function sliceIcon(s: Slice): IconName | undefined {
  if (s.icon) return s.icon;
  if (isAction(s)) return aboutAction(s.action).icon;
  if (isGroup(s)) return undefined;
  return 'go' in s ? (s.go === 'back' ? 'arrow-left' : 'layers') : undefined;
}

/** A slice as the geometry needs it. A page may say HERE and a group always says OPENS: never an icon alone. */
export function menuName(s: Slice): WheelName {
  if (isAction(s)) return { ...sliceName(s.label, humanName(s.action)), when: s.when, icon: sliceIcon(s) };
  return { label: s.label, icon: sliceIcon(s), when: isGroup(s) || 'page' in s ? true : undefined, must: true };
}
const MORE: WheelName = { label: 'More', icon: 'chevron-right', when: true, must: true };
const BACK: WheelName = { label: 'Back', icon: 'arrow-left', must: true };

export type MenuCell = { t: 'slice'; i: number } | { t: 'more' } | { t: 'back' };
export interface MenuLayout {
  form: WheelForm;
  /** What each of the form's keys is. In rows Back is the first key; in a ring it is the hub. */
  cells: MenuCell[];
  page: number;
  pages: number;
  /** Slices a screenful: slice `i` stands on page `floor(i / per)`. */
  per: number;
  /** How many screenfuls were laid out to find this one (a search by geometry: a few, however many slices). */
  laid: number;
  /** The width of the face its names are set in (wheel.ts `wheelFace`). */
  wide: number;
}

/** One screenful: the cells given, in the ring or, without room for it, in rows. */
function lay(names: readonly WheelName[], cells: readonly MenuCell[], w: number, h: number, wide: number, label: boolean, inside: boolean): Pick<MenuLayout, 'form' | 'cells' | 'wide'> {
  const of = (c: MenuCell) => (c.t === 'slice' ? names[c.i]! : c.t === 'more' ? MORE : BACK);
  const own_ = cells.map(of);
  const face = wheelFace(own_, w, h, wide, label);
  const form = wheelForm(own_, w, h, face, label);
  if (!inside || (form.form === 'ring' && form.hub * 2 >= KEY_TOUCH)) return { form, cells: [...cells], wide: face };
  const all: MenuCell[] = [{ t: 'back' }, ...cells];
  return { form: wheelUnrolled(all.map(of), w, h, face, label), cells: all, wide: face };
}

/**
 * What a ring of `names` shows in `w` by `h` px. All of it where every slice keeps a 44 px touch;
 * else as many as do, with "More" after them, which goes on round to the first again. Where not even
 * two keys have that room, the split with the largest.
 */
export function menuLayout(names: readonly WheelName[], w: number, h: number, o: { wide?: number; label?: boolean; inside?: boolean; page?: number } = {}): MenuLayout {
  const { wide = 1, label = false, inside = false, page = 0 } = o;
  const n = names.length;
  const slices = (from: number, to: number): MenuCell[] => Array.from({ length: to - from }, (_, k) => ({ t: 'slice', i: from + k }));
  // A screenful of `k`, measured as a full one: the keys stay the size they have.
  const cells = (k: number, from = 0): MenuCell[] => (k === n ? slices(0, n) : [...slices(from, from + k), { t: 'more' }]);
  let laid = 0;
  const draw = (k: number, from = 0) => (laid++, lay(names, cells(k, from), w, h, wide, label, inside));
  // The search goes by geometry alone: only a screenful whose keys can have their room is laid out.
  let pick: { k: number; at: ReturnType<typeof lay>; size: number } | null = null;
  let most = { k: n, size: -Infinity };
  for (let k = n; k >= 1; k--) {
    const size = mostTouch(k === n ? n : k + 1, w, h, label, inside);
    if (size > most.size + 0.5) most = { k, size };
    if (size < KEY_TOUCH) continue;
    const at = draw(k);
    const real = wheelTouch(at.form);
    if (!pick || real > pick.size + 0.5) pick = { k, at, size: real };
    if (real >= KEY_TOUCH) break;
  }
  if (!pick || pick.size < Math.min(KEY_TOUCH, most.size)) {
    const at = draw(most.k);
    const real = wheelTouch(at.form);
    if (!pick || real > pick.size) pick = { k: most.k, at, size: real };
  }
  const per = Math.max(1, pick.k);
  const pages = Math.max(1, Math.ceil(n / per));
  const p = ((page % pages) + pages) % pages;
  // The last screenful is a full one too (it repeats a few): the keys keep their size and place.
  const shown = p ? draw(per, Math.min(p * per, n - per)) : pick.at;
  return { ...shown, page: p, pages, per, laid };
}

/** The most a key can have in a screenful of `n` cells, whatever the names: the ring's, or the rows' with Back among them. */
function mostTouch(n: number, w: number, h: number, label: boolean, inside: boolean): number {
  const ring = inside && ringHub(n, w, h) < KEY_TOUCH ? 0 : ringTouch(n, w, h);
  return Math.max(ring, flatTouch(inside ? n + 1 : n, w, h, label));
}

function touch(e: WheelMenuEl, w: number, h: number): number {
  let least = Infinity;
  const ring = (list: readonly Slice[], label: string | undefined, inside: boolean) => {
    const names = list.map(menuName);
    least = Math.min(least, wheelTouch(lay(names, names.map((_, i): MenuCell => ({ t: 'slice', i })), w, h, 1, !!label, inside).form));
    list.forEach((s) => isGroup(s) && ring(s.items, s.label, true));
  };
  ring(withPages(e.items, SAMPLE_PAGES), e.label, false);
  return least;
}

/** The ring at a path of group places, and the groups on the way; a path that no longer leads there stops at the last that does. */
export function ringAt(list: readonly Slice[], path: readonly number[]): { items: readonly Slice[]; path: number[]; group: GroupSlice | null } {
  let at: { items: readonly Slice[]; path: number[]; group: GroupSlice | null } = { items: list, path: [], group: null };
  for (const i of path) {
    const s = at.items[i];
    if (!s || !isGroup(s)) break;
    at = { items: s.items, path: [...at.path, i], group: s };
  }
  return at;
}

// ---- The editor's changes: each gives a new list, or null where the limits do not allow it ---------------

type Path = readonly number[];
const clean = <T extends object>(o: T): T => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined)) as T;

/** The list with the ring at `path` changed by `fn`; a group left empty goes with it. */
function inRing(list: readonly Slice[], path: Path, fn: (ring: Slice[]) => Slice[]): Slice[] {
  if (!path.length) return fn([...list]);
  const [i, ...rest] = path;
  return list.flatMap((s, k) => {
    if (k !== i || !isGroup(s)) return [s];
    const next = inRing(s.items, rest, fn);
    return next.length ? [{ ...s, items: next }] : [];
  });
}
/** Whether a list keeps the limits: rings, slices a ring, slices in all. */
export function withinLimits(list: readonly Slice[]): boolean {
  let good = list.length <= MAX_SLICES && countSlices(list) <= MENU_SLICES;
  walkSlices(list, (s, _p, depth) => {
    if (isGroup(s) && (s.items.length > MAX_SLICES || depth >= MENU_DEPTH)) good = false;
  });
  return good;
}
/** The first ring keeps its two: a wheel of one slice is dropped when read. */
const kept = (list: Slice[]): Slice[] | null => (withinLimits(list) && list.length >= MIN_SLICES ? list : null);
const split = (path: Path): [Path, number] => [path.slice(0, -1), path[path.length - 1]!];

export const sliceAt = (list: readonly Slice[], path: Path): Slice | undefined => {
  const [ring, i] = split(path);
  const at = ringAt(list, ring);
  return at.path.length === ring.length ? at.items[i] : undefined;
};
export function patchSlice(list: readonly Slice[], path: Path, patch: Record<string, unknown>): Slice[] {
  const [ring, i] = split(path);
  return inRing(list, ring, (r) => r.map((s, k) => (k === i ? clean({ ...s, ...patch } as Slice) : s)));
}
export const setSlice = (list: readonly Slice[], path: Path, s: Slice): Slice[] | null => {
  const [ring, i] = split(path);
  return kept(inRing(list, ring, (r) => r.map((x, k) => (k === i ? s : x))));
};
/** After the last of the ring at `ring`. */
export const addSlice = (list: readonly Slice[], ring: Path, s: Slice): Slice[] | null => kept(inRing(list, ring, (r) => [...r, s]));
export function removeSlice(list: readonly Slice[], path: Path): Slice[] | null {
  const [ring, i] = split(path);
  return kept(inRing(list, ring, (r) => r.filter((_, k) => k !== i)));
}
export function moveSlice(list: readonly Slice[], path: Path, by: 1 | -1): Slice[] | null {
  const [ring, i] = split(path);
  const n = ringAt(list, ring).items.length;
  if (i + by < 0 || i + by >= n) return null;
  return inRing(list, ring, (r) => {
    [r[i], r[i + by]] = [r[i + by]!, r[i]!];
    return r;
  });
}
/** The slice in a new group, in its place. */
export function wrapSlice(list: readonly Slice[], path: Path, label: string): Slice[] | null {
  const s = sliceAt(list, path);
  return s ? setSlice(list, path, { label, items: [s] }) : null;
}
/** The slice as the last of a group beside it. */
export function putInto(list: readonly Slice[], path: Path, group: number): Slice[] | null {
  const [ring, i] = split(path);
  const s = sliceAt(list, path);
  const to = ringAt(list, ring).items[group];
  if (!s || !to || !isGroup(to) || group === i) return null;
  return kept(inRing(list, ring, (r) => r.map((x, k) => (k === group ? { ...to, items: [...to.items, s] } : x)).filter((_, k) => k !== i)));
}
/** The slice out of its group, after it; a group it was alone in goes. */
export function takeOut(list: readonly Slice[], path: Path): Slice[] | null {
  const [ring, i] = split(path);
  const s = sliceAt(list, path);
  if (!s || !ring.length) return null;
  const [above, g] = split(ring);
  return kept(
    inRing(list, above, (r) =>
      r.flatMap((x, k) => {
        if (k !== g || !isGroup(x)) return [x];
        const rest = x.items.filter((_, j) => j !== i);
        return rest.length ? [{ ...x, items: rest }, s] : [s];
      }),
    ),
  );
}

wheelHook.code = { read, actions, rules, touch };
