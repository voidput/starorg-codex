/**
 * The lists a player finds a panel in, in groups that fold, with a search: the overlay editor's
 * Parts column, the Add panel list of Arrange on screen (docs/plans/specs/overlay-designer.md,
 * "Parts list"), the cockpit editor's Panels column and Designer > Panels. Their rows are
 * `{ ref, name, from }` (overlayEdit.ts `panelOffers`, overlayArrange.ts `arrangeKit`); `from` says
 * where a panel comes from ("yours", "built-in, On foot", "pack: Name", "plugin: Name") and is what
 * the groups are made of, in the list's own order, unless the player picks another grouping: by what
 * a panel shows (`topic`, panelTopic.ts) or none. `viewParts` sorts and filters too. All of it is
 * for finding: nothing goes into a panel, a design or a share file. Pure; node tests
 * (tests/partlist.test.ts, tests/partview.test.ts).
 */

/** localStorage: the folded groups of the overlay editor's Parts list (a JSON array of group ids). */
export const PARTS_FOLDED_KEY = 'starorg:overlay-parts-folded';

export interface PartRow<T> {
  it: T;
  /** One of a kind in the list, where two packs bring one id. */
  key: string;
  /** What the row says under its name: only what its group's heading does not say already. */
  note: string;
}

export interface PartGroup<T> {
  /** Stable: kept in the folded list. */
  id: string;
  name: string;
  rows: PartRow<T>[];
}

export interface Listed {
  ref: string | null;
  name: string;
  from: string;
  /** What it shows (panelTopic.ts `topicFor`), for the groups by it. */
  topic?: { id: string; name: string; order: number };
  /** Its usual size on a page, for the sort by size. */
  cells?: readonly [number, number];
}

/** What the groups are made of: what a panel shows, where it comes from, or no groups. */
export const GROUPINGS = ['topic', 'from', 'none'] as const;
export type Grouping = (typeof GROUPINGS)[number];
export const GROUPING_LABEL: Readonly<Record<Grouping, string>> = { topic: 'What it shows', from: 'Where from', none: 'No groups' };
/** No "newest": panels are kept by id, without a date or an order of making. */
export const SORTS = ['listed', 'name', 'size'] as const;
export type Sort = (typeof SORTS)[number];
export const SORT_LABEL: Readonly<Record<Sort, string>> = { listed: 'As listed', name: 'Name', size: 'Size' };
/** Whose a panel is: the filter's chips. A plugin's panels are with the packs'. */
export const SOURCES = ['yours', 'built-in', 'pack'] as const;
export type Source = (typeof SOURCES)[number];
export const SOURCE_LABEL: Readonly<Record<Source, string>> = { yours: 'Yours', 'built-in': 'Built-in', pack: 'Packs' };

const BUILT_IN = /^built-in, (.+)$/;
const PACK = /^(pack|plugin): (.+)$/;

/**
 * What every row of a built-in group says under its name, where that group shows differently.
 * Navigation's parts show where the player is: over the game (with Navigation's own switch), never
 * on a stream (docs/plans/specs/nav-game-overlay.md, "Over the game"). Team's parts show your
 * teammates over the game; a stream design leaves them out (overlay_design.rs `read`: no Teammates
 * switch), and only a panel overlay with its Show teammates switch on puts them on a stream.
 */
export const GROUP_NOTES: Readonly<Record<string, string>> = {
  Navigation: 'Over the game; never on a stream',
  Team: 'Over the game; on a stream only in a panel overlay with Show teammates on',
  Timers: 'Runs with Live telemetry off',
};

/** The group a row belongs in, and what is left of its sub-line. */
function groupOf(it: Listed): { id: string; name: string; note: string } {
  if (it.ref === null) return { id: 'alerts', name: 'Alerts', note: it.from };
  if (it.from === 'yours') return { id: 'yours', name: 'Your panels', note: '' };
  const b = BUILT_IN.exec(it.from);
  if (b) return { id: `built-in:${b[1]}`, name: b[1]!, note: GROUP_NOTES[b[1]!] ?? '' };
  const p = PACK.exec(it.from);
  if (p) return { id: `${p[1]}:${p[2]}`, name: `${p[1] === 'pack' ? 'Pack' : 'Plugin'}: ${p[2]}`, note: '' };
  return { id: `from:${it.from}`, name: it.from || 'Other', note: '' };
}

/** Whose a row is; null for a part that is no panel (Alerts in words). */
export function sourceOf(it: Pick<Listed, 'ref' | 'from'>): Source | null {
  if (it.ref === null) return null;
  return it.from === 'yours' ? 'yours' : PACK.test(it.from) ? 'pack' : 'built-in';
}

/** Whose a row is, in the words under its name: "yours", "built-in", "pack: Night flight". */
export const sourceWords = (it: Pick<Listed, 'ref' | 'from'>): string => (BUILT_IN.test(it.from) ? 'built-in' : it.from);

function groupBy(it: Listed, by: Grouping): { id: string; name: string; note: string } {
  const g = groupOf(it);
  if (by === 'from') return g;
  // The heading does not say whose it is: the row does, before what its own group would say of it.
  const note = [sourceWords(it), it.ref === null ? '' : g.note].filter(Boolean).join(' · ');
  if (by === 'none') return { id: 'all', name: '', note };
  if (it.ref === null) return g;
  return it.topic ? { id: `topic:${it.topic.id}`, name: it.topic.name, note } : { id: 'topic:other', name: 'Other', note };
}

/**
 * The rows in groups: the parts that are no panel first, then the player's own, then the rest in the
 * list's order; by what they show, in the order of the built-in groups; or all in one without a name.
 */
export function partGroups<T extends Listed>(list: readonly T[], by: Grouping = 'from'): PartGroup<T>[] {
  const out = new Map<string, PartGroup<T> & { rank: number }>();
  const keys = new Map<string, number>();
  for (const it of list) {
    const g = groupBy(it, by);
    const id = it.ref ?? 'alerts';
    const n = keys.get(id) ?? 0;
    keys.set(id, n + 1);
    const row = { it, key: n ? `${id} ${n}` : id, note: g.note };
    const at = out.get(g.id);
    if (at) at.rows.push(row);
    else out.set(g.id, { id: g.id, name: g.name, rows: [row], rank: g.id === 'alerts' ? -2 : g.id === 'yours' ? -1 : by === 'topic' ? (it.topic?.order ?? Infinity) : 0 });
  }
  // A stable sort: the built-in and pack groups keep their order.
  return [...out.values()].sort((a, b) => (a.rank === b.rank ? 0 : a.rank - b.rank)).map(({ rank: _, ...g }) => g);
}

/** Lower case without accents, so "écran" finds "Ecran". */
export const foldText = (s: string): string => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** The words typed, folded; none for an empty or blank search. */
export const searchWords = (q: string): string[] => foldText(q).split(/\s+/).filter(Boolean);

/**
 * The groups with the rows a search finds: each word in the row's name, its group's name or its
 * sub-line (today's "built-in, On foot" too). No word: every group as it is. Groups without a hit
 * are left out.
 */
export function searchParts<T extends Listed>(groups: readonly PartGroup<T>[], q: string): { groups: PartGroup<T>[]; hits: number; searching: boolean } {
  const words = searchWords(q);
  if (!words.length) return { groups: [...groups], hits: groups.reduce((n, g) => n + g.rows.length, 0), searching: false };
  const found = groups.flatMap((g) => {
    const rows = g.rows.filter((r) => {
      // By where from, a panel's subject is not on screen: it finds nothing there.
      const text = foldText(`${r.it.name} ${g.name} ${r.it.from}${g.id === 'all' ? ` ${r.it.topic?.name ?? ''}` : ''}`);
      return words.every((w) => text.includes(w));
    });
    return rows.length ? [{ ...g, rows }] : [];
  });
  return { groups: found, hits: found.reduce((n, g) => n + g.rows.length, 0), searching: true };
}

/** The folded groups as saved: strings only, at most 200; anything else none. */
export function parseFolded(raw: string | null | undefined): string[] {
  try {
    const v: unknown = JSON.parse(raw ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && x.length <= 200).slice(0, 200) : [];
  } catch {
    return [];
  }
}

/** A group folded or opened in the saved list. */
export const toggleFolded = (folded: readonly string[], id: string): string[] => (folded.includes(id) ? folded.filter((x) => x !== id) : [...folded, id]);

// ---- Sort, filter and what is remembered -----------------------------------------------------------

/** How a list is shown: what the player picked, kept per place on this PC (partView.svelte.ts). */
export interface PartView {
  group: Grouping;
  sort: Sort;
  /** Only these; none: all. */
  sources: Source[];
  /** Only what is not on the page shown. */
  unused: boolean;
}

/** The lists whose view is remembered, and how each starts. */
export const VIEW_START = {
  cockpit: { group: 'topic', sort: 'listed', sources: [], unused: false },
  panels: { group: 'from', sort: 'listed', sources: [], unused: false },
  overlay: { group: 'from', sort: 'listed', sources: [], unused: false },
} as const satisfies Record<string, PartView>;
export type ViewPlace = keyof typeof VIEW_START;
/** localStorage: a list's view (JSON). */
export const VIEW_KEY = (place: ViewPlace): string => `starorg:panel-list:${place}`;
/** localStorage: its folded groups. The overlay editor's are the parts list's, shared with Build on screen. */
export const FOLDED_KEY = (place: ViewPlace): string => (place === 'overlay' ? PARTS_FOLDED_KEY : `starorg:panel-list-folded:${place}`);

/** A view as saved, field by field: anything that is not one of the choices is as the list starts. */
export function parseView(raw: string | null | undefined, start: PartView): PartView {
  let v: Record<string, unknown> = {};
  try {
    const got: unknown = JSON.parse(raw ?? '{}');
    if (typeof got === 'object' && got !== null) v = got as Record<string, unknown>;
  } catch {
    /* not JSON: as it starts */
  }
  const one = <V extends string>(x: unknown, of: readonly V[], or: V): V => (of.includes(x as V) ? (x as V) : or);
  const had = v.sources;
  return {
    group: one(v.group, GROUPINGS, start.group),
    sort: one(v.sort, SORTS, start.sort),
    sources: Array.isArray(had) ? SOURCES.filter((s) => had.includes(s)) : [...start.sources],
    unused: typeof v.unused === 'boolean' ? v.unused : start.unused,
  };
}

const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' });
/** Names as a person orders them: any case and accent, "Panel 2" before "Panel 10". */
export const byName = (a: { name: string }, b: { name: string }): number => collator.compare(a.name, b.name);
const area = (it: Listed): number => (it.cells ? it.cells[0] * it.cells[1] : 0);

/** The list in the order asked for; rows that are alike keep the list's. */
export function sortParts<T extends Listed>(list: readonly T[], sort: Sort): T[] {
  if (sort === 'listed') return [...list];
  return [...list].sort((a, b) => (sort === 'size' && area(b) - area(a)) || byName(a, b));
}

export interface PartsShown<T> {
  groups: PartGroup<T>[];
  /** Rows the filters and the search leave, and rows there are. */
  hits: number;
  total: number;
  searching: boolean;
  /** A filter that takes effect is on: a list may not be short without a word about it. */
  filtering: boolean;
}

/** The list as the player asked for it. `used`: how often the page shown has each panel; none for a list without a page. */
export function viewParts<T extends Listed>(list: readonly T[], view: PartView, query: string, used?: Readonly<Record<string, number>>): PartsShown<T> {
  const on = sourcesOn(list, view);
  const unused = view.unused && !!used;
  const left = list.filter((it) => {
    const s = sourceOf(it);
    return (!on.length || (s !== null && on.includes(s))) && !(unused && it.ref !== null && usedOf(used, it.ref));
  });
  const found = searchParts(partGroups(sortParts(left, view.sort), view.group), query);
  return { groups: found.groups, hits: found.hits, total: list.length, searching: found.searching, filtering: on.length > 0 || unused };
}

/** The chips there are: Packs only while the list has some. */
export const sourcesIn = (list: readonly Listed[]): Source[] => SOURCES.filter((s) => s !== 'pack' || list.some((it) => sourceOf(it) === 'pack'));
/** The chips pressed that are there: a remembered Packs does nothing once the packs are gone. */
export const sourcesOn = (list: readonly Listed[], view: Pick<PartView, 'sources'>): Source[] => (view.sources.length ? sourcesIn(list).filter((s) => view.sources.includes(s)) : []);

/** How often a page has a panel. */
export const usedOf = (used: Readonly<Record<string, number>> | undefined, ref: string | null): number => (used && ref !== null && Object.hasOwn(used, ref) ? used[ref]! : 0);
export function countUsed(panels: readonly { panel: string; tabs?: readonly string[] }[]): Record<string, number> {
  const out: Record<string, number> = Object.create(null);
  for (const p of panels) for (const ref of [p.panel, ...(p.tabs ?? [])]) out[ref] = (out[ref] ?? 0) + 1;
  return out;
}
