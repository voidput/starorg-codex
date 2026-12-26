/**
 * Blueprint finder (addendum §7.19): search, facet filters with counts, sort and the Collection's
 * grouping by category over the rows of `blueprint_finder` (the build's catalogue with every
 * channel's owners). Pure: the screen keeps the prefs (per channel, in localStorage) and renders
 * the view.
 *
 * Facet counts follow the usual rule: a facet's numbers apply every other filter but its own, so
 * a count says what you get when you add that value. "Owned" / "Missing" mean owned / not owned
 * by the picked characters (any character when none is picked) on the channels in view; picking
 * characters with "All" keeps every row and only changes whose ownership is shown and counted.
 *
 * "Missing for" compares: it keeps the rows none of its characters owns (from any source), on
 * top of the rest, so "Owned" + Character Alt + Missing for Me lists what Alt (or a guild list
 * pulled into a character) has and I lack. Its values are ANDed (missing for each of them), so a
 * Missing-for count is what the view gives with that character added. "Missions" sorts rows by
 * how missions award them (guaranteed, from a guaranteed pool, by chance, not from missions, not
 * known) and "Reputation" by the factions those missions pay. Both only count the missions of the
 * channels in view (or picked). The Plan's mission list (one entry per mission, what it still
 * has for you) is in `bpmissions.ts`.
 */
import type { BlueprintEarn, BlueprintFinder, BlueprintKind, BlueprintMission, BlueprintOwner, BlueprintRow } from './contract/types';
import { addedCmp, addedId, versionCmp } from './addedin.ts';

export type OwnedFilter = 'all' | 'owned' | 'missing';
export type SortKey = 'name' | 'kind' | 'manufacturer' | 'size' | 'acquired' | 'source' | 'owners' | 'best' | 'missions' | 'added';
export type Scope = 'channel' | 'all';
/** The Plan view's list: blueprints, or the missions that award them. */
export type PlanList = 'blueprints' | 'missions';
export type FacetId = 'kind' | 'type' | 'manufacturer' | 'size' | 'source' | 'character' | 'missing' | 'channel' | 'earn' | 'faction' | 'added' | 'mission_added';

/** Owner id of the unattributed set (core `finder::UNATTRIBUTED`; also in mock-finder.ts). */
export const UNATTRIBUTED = 'unattributed';

export const FACETS: FacetId[] = ['kind', 'type', 'manufacturer', 'size', 'source', 'character', 'missing', 'channel', 'earn', 'faction', 'added', 'mission_added'];

export interface FinderPrefs {
  scope: Scope;
  search: string;
  owned: OwnedFilter;
  kind: string[];
  type: string[];
  manufacturer: string[];
  size: string[];
  source: string[];
  character: string[];
  /** Characters none of whom may own a row ("Missing for"). */
  missing: string[];
  channel: string[];
  /** How missions award it: `guaranteed`, `pool`, `chance`, `none`, `unknown`. */
  earn: string[];
  /** Reputation factions of its missions (faction records; `none` = a mission paying none). */
  faction: string[];
  /** "New in": the game versions the blueprint was added in (`5.0`; never an "or earlier" one). */
  added: string[];
  /** "Mission new in": game versions one of its missions was added in (the Plan's Missions list keeps only those missions). */
  mission_added: string[];
  sort: SortKey;
  desc: boolean;
  /** The Plan view's list. */
  plan: PlanList;
}

export const DEFAULT_PREFS: FinderPrefs = {
  scope: 'channel',
  search: '',
  owned: 'owned',
  kind: [],
  type: [],
  manufacturer: [],
  size: [],
  source: [],
  character: [],
  missing: [],
  channel: [],
  earn: [],
  faction: [],
  added: [],
  mission_added: [],
  sort: 'name',
  desc: false,
  plan: 'blueprints',
};

/**
 * Sort orders. The labels are the Blueprints table's column headers where a column sorts by it
 * (Blueprint, Type, Owned by, Best way to get it, Missions), so the Sort control and the headers
 * name one sort the same way.
 */
export const SORTS: { id: SortKey; label: string }[] = [
  { id: 'name', label: 'Blueprint' },
  { id: 'kind', label: 'Type' },
  { id: 'owners', label: 'Owned by' },
  { id: 'best', label: 'Best way to get it' },
  { id: 'missions', label: 'Missions' },
  { id: 'manufacturer', label: 'Maker' },
  { id: 'size', label: 'Size / grade' },
  { id: 'acquired', label: 'Acquired' },
  { id: 'source', label: 'Source' },
  { id: 'added', label: 'Added in' },
];

/** Sorts whose first click lists the most first (most owners, newest acquired). */
export const firstDesc = (k: SortKey) => k === 'owners' || k === 'acquired' || k === 'added';

export const KINDS: { id: BlueprintKind; label: string }[] = [
  { id: 'ship-component', label: 'Ship component' },
  { id: 'ship-weapon', label: 'Ship weapon' },
  { id: 'fps-weapon', label: 'FPS weapon' },
  { id: 'armor', label: 'Armor' },
  { id: 'fps-ammo', label: 'FPS ammo' },
  { id: 'mission-item', label: 'Mission item' },
  { id: 'other', label: 'Other' },
];
const KIND_RANK = new Map(KINDS.map((k, i) => [k.id, i]));
export const kindLabel = (k: BlueprintKind) => KINDS.find((x) => x.id === k)?.label ?? k;

/** Stored source kinds -> facet ids. */
export function sourceId(s: string): string {
  if (s === 'log') return 'log';
  if (s === 'import:smart-citizen') return 'smart-citizen';
  if (s.startsWith('starorg:')) return 'starorg';
  return s;
}
const SOURCE_LABELS: Record<string, string> = { log: 'Game log', 'smart-citizen': 'Smart Citizen', starorg: 'StarOrg', manual: 'Added by hand' };
const SOURCE_RANK = ['log', 'smart-citizen', 'starorg', 'manual'];
export const sourceLabel = (id: string) => SOURCE_LABELS[id] ?? id;
/** A stored source for display: `StarOrg (Org)` keeps the org name. */
export const sourceText = (s: string) => (s.startsWith('starorg:') ? `StarOrg (${s.slice(8)})` : sourceLabel(sourceId(s)));

const CLASSES = ['light', 'medium', 'heavy'];
/** Size facet id: `s3`, or the armor weight (`medium`), or `none`. */
export function sizeId(r: BlueprintRow): string {
  if (r.size !== null) return `s${r.size}`;
  if (r.class) return r.class.toLowerCase();
  return 'none';
}
export function sizeLabel(id: string): string {
  if (id === 'none') return 'No size';
  if (/^s\d+$/.test(id)) return `S${id.slice(1)}`;
  return id.charAt(0).toUpperCase() + id.slice(1);
}
function sizeRank(id: string): number {
  if (/^s\d+$/.test(id)) return Number(id.slice(1));
  const c = CLASSES.indexOf(id);
  return c >= 0 ? 100 + c : 1000;
}

export const makerId = (r: BlueprintRow) => r.manufacturer ?? 'none';

/** "Earn it" facet ids, in facet order. */
export const EARNS: { id: string; label: string }[] = [
  { id: 'guaranteed', label: 'Guaranteed' },
  { id: 'pool', label: 'From a guaranteed pool' },
  { id: 'chance', label: 'By chance' },
  { id: 'none', label: 'Not from missions' },
  { id: 'unknown', label: 'Not known' },
];
/** A row's mission entries on these channels; null when none of them read its build's contracts. */
export function earnFor(r: BlueprintRow, chans: ReadonlySet<string>): BlueprintEarn[] | null {
  const read = Array.isArray(r.earn_read) ? r.earn_read : [];
  if (!read.some((c) => chans.has(c))) return null;
  return (Array.isArray(r.earn) ? r.earn : []).filter((e) => e.channels.some((c) => chans.has(c)));
}
/** How missions award it: the surest entry, or none, or not known. */
export function earnId(list: BlueprintEarn[] | null): string {
  if (list === null) return 'unknown';
  if (!list.length) return 'none';
  if (list.some((e) => e.award === 'guaranteed')) return 'guaranteed';
  return list.some((e) => e.award === 'guaranteed-pool') ? 'pool' : 'chance';
}
/** A `25%` / `17%` wording as 0..1; null for anything else (`Some variants only`). */
export function pctOf(s: string | null | undefined): number | null {
  const m = s ? /^\s*(\d+(?:\.\d+)?)\s*%\s*$/.exec(s) : null;
  return m ? Math.min(1, Number(m[1]) / 100) : null;
}
/**
 * The chance one completion awards this blueprint, 0..1, when the data says it: guaranteed is
 * 1; a pool is the pool's odds (`Guaranteed` or `25%`) times this blueprint's share of the draws
 * (`pick`, else 1 of the pool's size when that is one number). Null when either is not known
 * (`Some variants only`, a `4–6` pool without weights).
 */
export function perRun(e: Pick<BlueprintEarn, 'award' | 'odds' | 'pool' | 'pick'>): number | null {
  if (e.award === 'guaranteed') return 1;
  const odds = /^guaranteed$/i.test(e.odds.trim()) ? 1 : pctOf(e.odds);
  const size = /^\d+$/.test(e.pool.trim()) ? Number(e.pool) : null;
  const share = pctOf(e.pick) ?? (size ? 1 / size : null);
  return odds === null || share === null ? null : odds * share;
}
const AWARD_RANK: Record<BlueprintEarn['award'], number> = { guaranteed: 3, 'guaranteed-pool': 2, chance: 1 };
/** How sure one entry is, higher = surer: the kind of award first, then the chance per run. */
export const earnRank = (e: BlueprintEarn) => AWARD_RANK[e.award] + (perRun(e) ?? 0) * 0.999;
/** A row's surest entry as a number (the "Best way to get it" sort): -1 none, -2 not known. */
export function earnScore(list: BlueprintEarn[] | null): number {
  if (list === null) return -2;
  if (!list.length) return -1;
  return Math.max(...list.map(earnRank));
}
/** Missions (distinct) of these entries; null when not known. */
export const missionCount = (list: BlueprintEarn[] | null): number | null => (list === null ? null : new Set(list.map((e) => e.mission)).size);
/** The mission an earn entry names (null when the index is off the table). */
export const missionOf = (data: Pick<BlueprintFinder, 'missions'>, e: BlueprintEarn): BlueprintMission | null => (Array.isArray(data.missions) ? (data.missions[e.mission] ?? null) : null);
/** Reputation facet ids of a mission: its factions, or `none`. */
export const factionIds = (m: BlueprintMission | null): string[] => (m && m.factions.length ? m.factions : ['none']);
/** A mission for display: its in-game title, else its contract record. */
export const missionTitle = (m: BlueprintMission) => m.title ?? m.record;
export const makerLabel = (r: BlueprintRow) => r.manufacturer_name ?? r.manufacturer ?? 'Unknown maker';

// Prefs ------------------------------------------------------------------------------------

export const PREFS_KEY = (install: string, channel: string) => `starorg.blueprints.finder.v1:${install}/${channel}`;

const oneOf = <X extends string>(v: unknown, list: readonly X[], d: X): X => (typeof v === 'string' && (list as readonly string[]).includes(v) ? (v as X) : d);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').slice(0, 200) : []);

/** Stored prefs, or the defaults for anything missing or malformed. */
export function parsePrefs(raw: string | null): FinderPrefs {
  let o: Record<string, unknown> = {};
  try {
    const v = raw ? JSON.parse(raw) : null;
    if (v && typeof v === 'object' && !Array.isArray(v)) o = v as Record<string, unknown>;
  } catch {
    /* defaults */
  }
  const d = DEFAULT_PREFS;
  return {
    scope: oneOf(o.scope, ['channel', 'all'] as const, d.scope),
    search: typeof o.search === 'string' ? o.search.slice(0, 200) : '',
    owned: oneOf(o.owned, ['all', 'owned', 'missing'] as const, d.owned),
    kind: strings(o.kind),
    type: strings(o.type),
    manufacturer: strings(o.manufacturer),
    size: strings(o.size),
    source: strings(o.source),
    character: strings(o.character),
    missing: strings(o.missing),
    channel: strings(o.channel),
    earn: strings(o.earn).filter((x) => EARNS.some((e) => e.id === x)),
    faction: strings(o.faction),
    added: strings(o.added),
    mission_added: strings(o.mission_added),
    sort: oneOf(o.sort, SORTS.map((s) => s.id), d.sort),
    desc: o.desc === true,
    // An older stored `group` is ignored.
    plan: oneOf(o.plan, ['blueprints', 'missions'] as const, d.plan),
  };
}

export function toggle(p: FinderPrefs, f: FacetId, id: string): FinderPrefs {
  const cur = p[f];
  return { ...p, [f]: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id] };
}

// Search -----------------------------------------------------------------------------------

export function fold(s: string): string {
  return s
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim();
}

function subsequence(needle: string, hay: string): boolean {
  let i = 0;
  for (let j = 0; j < hay.length && i < needle.length; j++) if (hay[j] === needle[i]) i++;
  return i === needle.length;
}

// Rows are replaced whole on every load, so the folded text of one row object never goes stale.
const ownCache = new WeakMap<BlueprintRow, { hay: string; compact: string }>();
/** A row's own search text (name, record, type, maker), folded and padded: ` words `. */
export function ownText(r: BlueprintRow): { hay: string; compact: string } {
  let t = ownCache.get(r);
  if (!t) ownCache.set(r, (t = { hay: ` ${fold([r.name, r.record ?? '', r.type_label ?? '', r.manufacturer_name ?? '', r.manufacturer ?? ''].join(' '))} `, compact: fold(r.name).replace(/ /g, '') }));
  return t;
}

// Missions are replaced whole with the payload too.
const missionCache = new WeakMap<BlueprintMission, string>();
/** A mission's search text (`missionWords`), folded and padded: ` words `. Cached per mission. */
export function missionFold(m: BlueprintMission): string {
  let t = missionCache.get(m);
  if (t === undefined) missionCache.set(m, (t = ` ${fold(missionWords(m))} `));
  return t;
}

/**
 * 3 = every word found in the blueprint's own text (name, record, type, maker); 2 = every word
 * found as text, some only in `more` (the folded text of the missions that award it, so a
 * mission's name finds its blueprints); 1 = fuzzy (a word of 4+ letters found in order in the
 * name, gaps allowed: `scnn` finds "Synthetic Cannon"); 0 = no match. While searching, higher
 * scores list first, so the blueprint typed comes before the ones only its mission's title
 * names. `query` keeps fuzzy hits only when no row matches as text.
 */
export function matchScore(r: BlueprintRow, words: string[], more = ''): number {
  if (!words.length) return 3;
  const { hay, compact } = ownText(r);
  let score = 3;
  for (const w of words) {
    if (hay.includes(w)) continue;
    if (more.includes(w)) score = Math.min(score, 2);
    else if (w.length >= 4 && subsequence(w, compact)) score = 1;
    else return 0;
  }
  return score;
}

// The view ---------------------------------------------------------------------------------

export interface FacetValue {
  id: string;
  label: string;
  count: number;
  on: boolean;
}

export interface Group {
  id: string;
  label: string;
  rows: BlueprintRow[];
}

/** Id of a mission: by what it is, not its index (a selection outlives a reload). */
export const missionGroupId = (m: Pick<BlueprintMission, 'title' | 'record' | 'generator'>) => `m:${m.title ?? ''}|${m.record}|${m.generator}`;

export interface FinderView {
  /** Matching rows, sorted. */
  rows: BlueprintRow[];
  /** With `byKind`: the rows per category. */
  groups: Group[] | null;
  facets: Record<FacetId, FacetValue[]>;
  owned: Record<OwnedFilter, number>;
  /** Rows in view before any filter. */
  total: number;
}

export interface ViewCtx {
  /** Channels in view (the current one, or all). */
  channels: string[];
  characterName: (id: string) => string;
  /** A row just marked by hand, or unmarked, stays listed while it is open, whatever the filters say. */
  keep?: string | null;
  /** Group the rows by category (the Collection). */
  byKind?: boolean;
}

/** A mission's search text: its title, the factions it pays reputation with and its systems. */
export const missionWords = (m: BlueprintMission): string => [missionTitle(m), ...m.reputation, ...m.systems].join(' ');

/** The folded search text of the missions of these earn entries (titles, factions, systems). */
export const missionText = (data: Pick<BlueprintFinder, 'missions'>, earn: BlueprintEarn[] | null): string =>
  (earn ?? [])
    .map((e) => missionOf(data, e))
    .filter((m): m is BlueprintMission => m !== null)
    .map(missionFold)
    .join('');

/** Owners on the channels in view and (when set) the picked channels. */
function scoped(r: BlueprintRow, chans: Set<string>): BlueprintOwner[] {
  return r.owners.filter((o) => chans.has(o.channel));
}

/** The rows of these channels: in one of their builds, or owned on one of them. */
export function rowsInView(data: Pick<BlueprintFinder, 'rows'>, chans: ReadonlySet<string>): BlueprintRow[] {
  return (Array.isArray(data.rows) ? data.rows : []).filter((r) => r.channels.some((c) => chans.has(c)) || r.owners.some((o) => chans.has(o.channel)));
}

interface Eval {
  r: BlueprintRow;
  score: number;
  own: BlueprintOwner[];
  owners: Set<string>;
  earn: BlueprintEarn[] | null;
  factions: Set<string>;
  /** "Mission new in" versions of its missions on the channels in view. */
  missionNew: Set<string>;
  byChars: BlueprintOwner[];
  pass: Record<FacetId, boolean>;
  ownedOk: boolean;
  ownedAny: boolean;
}

/** The prefs read once per query: channels, characters, search words. */
function scope(p: FinderPrefs, ctx: ViewCtx) {
  const inView = new Set(ctx.channels);
  const picked = new Set(p.channel.filter((c) => inView.has(c)));
  return { inView, picked, chans: picked.size ? picked : inView, chars: new Set(p.character), lacking: new Set(p.missing), words: fold(p.search).split(' ').filter(Boolean) };
}

/** One row against the prefs: its search score, each facet's verdict and the owned toggle's. */
function evaluate(data: BlueprintFinder, p: FinderPrefs, s: ReturnType<typeof scope>, r: BlueprintRow): Eval {
  const { picked, chans, chars, lacking, words } = s;
  // Missions count on the channels in view (or picked), like ownership.
  const earn = earnFor(r, chans);
  const score = matchScore(r, words, words.length ? missionText(data, earn) : '');
  const own = scoped(r, chans);
  const byChars = chars.size ? own.filter((o) => chars.has(o.character)) : own;
  const ownedAny = byChars.length > 0;
  const srcs = new Set(byChars.flatMap((o) => o.sources.map(sourceId)));
  const inChan = r.channels.some((c) => chans.has(c)) || own.length > 0;
  const owners = new Set(own.map((o) => o.character));
  const factions = new Set((earn ?? []).flatMap((e) => factionIds(missionOf(data, e))));
  const missionNew = new Set((earn ?? []).map((e) => addedId(missionOf(data, e)?.added)).filter((v): v is string => v !== null));
  const pass: Record<FacetId, boolean> = {
    kind: !p.kind.length || p.kind.includes(r.kind),
    type: !p.type.length || (r.type_label !== null && p.type.includes(r.type_label)),
    manufacturer: !p.manufacturer.length || p.manufacturer.includes(makerId(r)),
    size: !p.size.length || p.size.includes(sizeId(r)),
    source: !p.source.length || p.source.some((s) => srcs.has(s)),
    // Characters say whose ownership counts; the owned toggle filters by it.
    character: true,
    // Missing for: none of these characters owns it (any source).
    missing: ![...lacking].some((c) => owners.has(c)),
    channel: !picked.size || inChan,
    earn: !p.earn.length || p.earn.includes(earnId(earn)),
    faction: !p.faction.length || [...factions].some((g) => p.faction.includes(g)),
    added: !p.added.length || p.added.includes(addedId(r.added) ?? ''),
    mission_added: !p.mission_added.length || p.mission_added.some((v) => missionNew.has(v)),
  };
  // Maybe owned counts as not owned.
  const ownedOk = p.owned === 'all' || (p.owned === 'owned' ? ownedAny : !ownedAny);
  return { r, score, own, owners, earn, factions, missionNew, byChars, pass, ownedOk, ownedAny };
}

const passAll = (e: Eval, except?: FacetId) => FACETS.every((f) => f === except || e.pass[f]);

/**
 * Prefs that show the row `key` (a jump to another blueprint): only what hides it is cleared,
 * the search, a facet, the owned toggle or Missing for; the characters whose ownership counts
 * stay. The same prefs when it is listed already (or not in view at all).
 */
export function revealPrefs(data: BlueprintFinder, p: FinderPrefs, ctx: ViewCtx, key: string): FinderPrefs {
  const shows = (q: FinderPrefs) => query(data, q, ctx).rows.some((r) => r.key === key);
  const r = (Array.isArray(data.rows) ? data.rows : []).find((x) => x.key === key);
  if (!r || shows(p)) return p;
  const e = evaluate(data, p, scope(p, ctx), r);
  let q: FinderPrefs = { ...p };
  if (!e.score) q.search = '';
  for (const f of FACETS) if (!e.pass[f]) q = { ...q, [f]: [] };
  if (!e.ownedOk) q.owned = 'all';
  // A fuzzy hit hidden by text hits: the search goes too.
  if (!shows(q) && q.search) q.search = '';
  return q;
}

export function query(data: BlueprintFinder, p: FinderPrefs, ctx: ViewCtx): FinderView {
  const s = scope(p, ctx);
  const { inView, chars } = s;
  const rows = rowsInView(data, inView);
  let evals: Eval[] = [];
  for (const r of rows) {
    const e = evaluate(data, p, s, r);
    if (e.score) evals.push(e);
  }
  // Letters-in-order matches only when nothing matches as text.
  if (evals.some((e) => e.score >= 2)) evals = evals.filter((e) => e.score >= 2);

  // Facet counts: every other filter applies (the owned toggle too).
  const counts: Record<FacetId, Map<string, number>> = Object.fromEntries(FACETS.map((f) => [f, new Map()])) as Record<FacetId, Map<string, number>>;
  const bump = (f: FacetId, id: string) => counts[f].set(id, (counts[f].get(id) ?? 0) + 1);
  for (const e of evals) {
    const { r } = e;
    for (const f of FACETS) {
      if (f === 'character') {
        // Per character: rows that character owns (from the picked sources), or lacks with
        // "Missing". The source filter is applied per character here.
        if (!FACETS.every((x) => x === 'character' || x === 'source' || e.pass[x])) continue;
        for (const c of data.characters) {
          const mine = e.own.filter((o) => o.character === c.id && (!p.source.length || o.sources.some((s) => p.source.includes(sourceId(s)))));
          if (p.owned === 'missing' ? !mine.length : mine.length > 0) bump(f, c.id);
        }
        continue;
      }
      if (f === 'channel') {
        // Per channel: rows owned there (from the picked characters and sources), missing
        // there (in its build), or in its build at all, as the owned toggle says.
        if (!FACETS.every((x) => x === 'channel' || x === 'source' || e.pass[x])) continue;
        for (const c of inView) {
          const mine = r.owners.filter((o) => o.channel === c && (!chars.size || chars.has(o.character)) && (!p.source.length || o.sources.some((s) => p.source.includes(sourceId(s)))));
          const inBuild = r.channels.includes(c);
          if (p.owned === 'owned' ? mine.length > 0 : p.owned === 'missing' ? inBuild && !mine.length : inBuild || mine.length > 0) bump(f, c);
        }
        continue;
      }
      if (f === 'missing') {
        // ANDed: a character's number is the view with that character added (its own picks apply).
        if (!passAll(e) || !e.ownedOk) continue;
        for (const c of data.characters) if (!e.owners.has(c.id)) bump(f, c.id);
        continue;
      }
      if (!passAll(e, f) || !e.ownedOk) continue;
      if (f === 'kind') bump(f, r.kind);
      else if (f === 'type') r.type_label !== null && bump(f, r.type_label);
      else if (f === 'manufacturer') bump(f, makerId(r));
      else if (f === 'size') bump(f, sizeId(r));
      else if (f === 'source') for (const s of new Set(e.byChars.flatMap((o) => o.sources.map(sourceId)))) bump(f, s);
      else if (f === 'earn') bump(f, earnId(e.earn));
      else if (f === 'faction') for (const g of e.factions) bump(f, g);
      else if (f === 'added') {
        const v = addedId(r.added);
        if (v) bump(f, v);
      } else if (f === 'mission_added') for (const v of e.missionNew) bump(f, v);

    }
  }
  const owned: Record<OwnedFilter, number> = { all: 0, owned: 0, missing: 0 };
  for (const e of evals) {
    if (!passAll(e)) continue;
    owned.all++;
    if (e.ownedAny) owned.owned++;
    else owned.missing++;
  }

  const labels: Record<FacetId, (id: string) => string> = {
    kind: (id) => kindLabel(id as BlueprintKind),
    type: (id) => id,
    manufacturer: (id) => (id === 'none' ? 'Unknown maker' : (rows.find((r) => r.manufacturer === id)?.manufacturer_name ?? id)),
    size: sizeLabel,
    source: sourceLabel,
    character: ctx.characterName,
    missing: ctx.characterName,
    channel: (id) => id,
    earn: (id) => EARNS.find((x) => x.id === id)?.label ?? id,
    faction: (id) => {
      if (id === 'none') return 'No reputation';
      for (const m of Array.isArray(data.missions) ? data.missions : []) {
        const i = m.factions.indexOf(id);
        if (i >= 0) return m.reputation[i] ?? id;
      }
      return id;
    },
    added: (id) => id,
    mission_added: (id) => id,
  };
  const order: Record<FacetId, (a: FacetValue, b: FacetValue) => number> = {
    kind: (a, b) => (KIND_RANK.get(a.id as BlueprintKind) ?? 99) - (KIND_RANK.get(b.id as BlueprintKind) ?? 99),
    type: (a, b) => b.count - a.count || cmp(a.label, b.label),
    manufacturer: (a, b) => (a.id === 'none' ? 1 : 0) - (b.id === 'none' ? 1 : 0) || cmp(a.label, b.label),
    size: (a, b) => sizeRank(a.id) - sizeRank(b.id),
    source: (a, b) => rank(SOURCE_RANK, a.id) - rank(SOURCE_RANK, b.id) || cmp(a.id, b.id),
    character: (a, b) => cmp(a.label, b.label) || cmp(a.id, b.id),
    missing: (a, b) => cmp(a.label, b.label) || cmp(a.id, b.id),
    channel: (a, b) => ctx.channels.indexOf(a.id) - ctx.channels.indexOf(b.id),
    earn: (a, b) => rank(EARNS.map((x) => x.id), a.id) - rank(EARNS.map((x) => x.id), b.id),
    faction: (a, b) => (a.id === 'none' ? 1 : 0) - (b.id === 'none' ? 1 : 0) || b.count - a.count || cmp(a.label, b.label),
    // Newest first.
    added: (a, b) => versionCmp(b.id, a.id),
    mission_added: (a, b) => versionCmp(b.id, a.id),
  };
  const facets = {} as Record<FacetId, FacetValue[]>;
  for (const f of FACETS) {
    const ids = new Set([...counts[f].keys(), ...p[f]]);
    if (f === 'character' || f === 'missing') for (const c of data.characters) ids.add(c.id);
    if (f === 'channel') for (const c of ctx.channels) ids.add(c);
    facets[f] = [...ids].map((id) => ({ id, label: labels[f](id), count: counts[f].get(id) ?? 0, on: p[f].includes(id) })).sort(order[f]);
  }

  const hits = evals.filter((e) => (e.ownedOk && passAll(e)) || e.r.key === ctx.keep);
  const sorted = sortRows(hits, p, s.words.length > 0);
  return { rows: sorted.map((e) => e.r), groups: ctx.byKind ? byKind(sorted) : null, facets, owned, total: rows.length };
}

const cmp = (a: string, b: string) => a.localeCompare(b, 'en', { sensitivity: 'base', numeric: true });
const rank = (list: string[], id: string) => {
  const i = list.indexOf(id);
  return i < 0 ? list.length : i;
};

interface Sortable {
  r: BlueprintRow;
  score: number;
  byChars: BlueprintOwner[];
  /** Its missions on the channels in view; null = not known. */
  earn: BlueprintEarn[] | null;
}

/** Earliest acquired time over the owners in view. */
export function acquired(owners: BlueprintOwner[]): string | null {
  let best: string | null = null;
  for (const o of owners) if (o.acquired && (best === null || o.acquired < best)) best = o.acquired;
  return best;
}

/** Earliest time the player marked it by hand, over these owners. */
export const markedAt = (owners: BlueprintOwner[]): string | null => owners.reduce<string | null>((best, o) => (o.marked && (best === null || o.marked < best) ? o.marked : best), null);

/** Distinct characters among the owners in view. */
export const ownerCount = (owners: BlueprintOwner[]) => new Set(owners.map((o) => o.character)).size;

function sortRows<E extends Sortable>(list: E[], p: FinderPrefs, searching: boolean): E[] {
  const dir = p.desc ? -1 : 1;
  // Unknown values sort last in both directions.
  const nulls = <V>(a: V | null, b: V | null, c: (x: V, y: V) => number) => (a === null ? (b === null ? 0 : 1) : b === null ? -1 : dir * c(a, b));
  const name = (a: E, b: E) => cmp(a.r.name, b.r.name) || cmp(a.r.key, b.r.key);
  const by: Record<SortKey, (a: E, b: E) => number> = {
    name: (a, b) => dir * name(a, b),
    kind: (a, b) => dir * ((KIND_RANK.get(a.r.kind) ?? 99) - (KIND_RANK.get(b.r.kind) ?? 99)) || nulls(a.r.type_label, b.r.type_label, cmp) || name(a, b),
    manufacturer: (a, b) => nulls(a.r.manufacturer ? makerLabel(a.r) : null, b.r.manufacturer ? makerLabel(b.r) : null, cmp) || name(a, b),
    size: (a, b) => {
      const sa = sizeId(a.r);
      const sb = sizeId(b.r);
      return nulls(sa === 'none' ? null : sizeRank(sa), sb === 'none' ? null : sizeRank(sb), (x, y) => x - y) || nulls(a.r.grade, b.r.grade, cmp) || name(a, b);
    },
    acquired: (a, b) => nulls(acquired(a.byChars), acquired(b.byChars), (x, y) => (x < y ? -1 : x > y ? 1 : 0)) || name(a, b),
    source: (a, b) => {
      const s = (e: E) => {
        const ids = e.byChars.flatMap((o) => o.sources.map(sourceId));
        return ids.length ? Math.min(...ids.map((i) => rank(SOURCE_RANK, i))) : null;
      };
      return nulls(s(a), s(b), (x, y) => x - y) || name(a, b);
    },
    owners: (a, b) => dir * (ownerCount(a.byChars) - ownerCount(b.byChars)) || name(a, b),
    // Surest first (desc: least sure first); not known last in both directions.
    best: (a, b) => nulls(a.earn === null ? null : earnScore(a.earn), b.earn === null ? null : earnScore(b.earn), (x, y) => y - x) || name(a, b),
    // Most missions first.
    missions: (a, b) => nulls(missionCount(a.earn), missionCount(b.earn), (x, y) => y - x) || name(a, b),
    // Oldest first (desc, its first click: newest first); not known last in both directions.
    added: (a, b) => nulls(a.r.added ?? null, b.r.added ?? null, addedCmp) || name(a, b),
  };
  const f = by[p.sort];
  // While searching, the blueprint's own text first, then mission-title hits, then fuzzy ones.
  return [...list].sort((a, b) => (searching ? b.score - a.score : 0) || f(a, b));
}

/** The rows per category, in the categories' usual order (each in the list's order). */
function byKind(list: Sortable[]): Group[] {
  const m = new Map<string, Group>();
  for (const { r } of list) {
    let g = m.get(r.kind);
    if (!g) m.set(r.kind, (g = { id: r.kind, label: kindLabel(r.kind), rows: [] }));
    g.rows.push(r);
  }
  return [...m.values()].sort((a, b) => (KIND_RANK.get(a.id as BlueprintKind) ?? 99) - (KIND_RANK.get(b.id as BlueprintKind) ?? 99));
}
