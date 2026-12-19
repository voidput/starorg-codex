/**
 * Blueprint finder (addendum §7.19): search, facet filters with counts, sort and group over the
 * rows of `blueprint_finder` (the build's catalogue with every channel's owners). Pure: the screen
 * keeps the prefs (per channel, in localStorage) and renders the view.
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
 * channels in view (or picked).
 *
 * Group by "Mission" turns the table around: one group per mission with the blueprints it can
 * award (a blueprint sits under each of its missions), and each header says how many of them
 * are owned and how many are still needed. Those two numbers ignore the owned toggle, so
 * "Missing" + Mission lists the missions worth running with what each still has for you.
 */
import type { BlueprintEarn, BlueprintFinder, BlueprintKind, BlueprintMission, BlueprintOwner, BlueprintRow } from './contract/types';

export type OwnedFilter = 'all' | 'owned' | 'missing';
export type SortKey = 'name' | 'kind' | 'manufacturer' | 'size' | 'acquired' | 'source' | 'owners' | 'best' | 'missions';
export type GroupKey = 'none' | 'kind' | 'manufacturer' | 'character' | 'mission';
export type Scope = 'channel' | 'all';
export type FacetId = 'kind' | 'type' | 'manufacturer' | 'size' | 'source' | 'character' | 'missing' | 'channel' | 'earn' | 'faction';

/** Owner id of the unattributed set (core `finder::UNATTRIBUTED`; also in mock-finder.ts). */
export const UNATTRIBUTED = 'unattributed';

export const FACETS: FacetId[] = ['kind', 'type', 'manufacturer', 'size', 'source', 'character', 'missing', 'channel', 'earn', 'faction'];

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
  sort: SortKey;
  desc: boolean;
  group: GroupKey;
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
  sort: 'name',
  desc: false,
  group: 'none',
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
];

export const GROUPS: { id: GroupKey; label: string }[] = [
  { id: 'none', label: 'No groups' },
  { id: 'kind', label: 'Category' },
  { id: 'manufacturer', label: 'Manufacturer' },
  { id: 'character', label: 'Character' },
  { id: 'mission', label: 'Mission' },
];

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
const SOURCE_LABELS: Record<string, string> = { log: 'Game log', 'smart-citizen': 'Smart Citizen', starorg: 'StarOrg' };
const SOURCE_RANK = ['log', 'smart-citizen', 'starorg'];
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
    sort: oneOf(o.sort, SORTS.map((s) => s.id), d.sort),
    desc: o.desc === true,
    group: oneOf(o.group, GROUPS.map((g) => g.id), d.group),
  };
}

/** Number of active filters (search, owned toggle and every facet value). */
/** Channel picks only count in the All channels view (the one-channel view ignores them). */
export function activeFilters(p: FinderPrefs, allChannels = true): number {
  return (p.search.trim() ? 1 : 0) + (p.owned !== DEFAULT_PREFS.owned ? 1 : 0) + FACETS.reduce((n, f) => n + (f === 'channel' && !allChannels ? 0 : p[f].length), 0);
}

/** Every filter back to its default; sort, group and scope stay. */
export function clearFilters(p: FinderPrefs): FinderPrefs {
  return { ...p, search: '', owned: DEFAULT_PREFS.owned, kind: [], type: [], manufacturer: [], size: [], source: [], character: [], missing: [], channel: [], earn: [], faction: [] };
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

/**
 * 3 = every word found in the blueprint's own text (name, record, type, maker); 2 = every word
 * found as text, some only in `extra` (the titles of the missions that award it, so a mission's
 * name finds its blueprints); 1 = fuzzy (a word of 4+ letters found in order in the name, gaps
 * allowed: `scnn` finds "Synthetic Cannon"); 0 = no match. While searching, higher scores list
 * first, so the blueprint typed comes before the ones only its mission's title names. `query`
 * keeps fuzzy hits only when no row matches as text.
 */
export function matchScore(r: BlueprintRow, words: string[], extra = ''): number {
  if (!words.length) return 3;
  const { hay, compact } = ownText(r);
  const more = extra ? ` ${fold(extra)} ` : '';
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
  /**
   * Mission groups: of the blueprints the mission awards that pass every filter but the owned
   * toggle, how many the characters in view own and how many they lack.
   */
  have?: number;
  need?: number;
}

/** Group ids of the rows no mission awards, and of those whose missions are not known. */
export const NO_MISSION = 'none';
export const MISSION_UNKNOWN = 'unknown';
/** Character group of the maybe-owned rows (not a character id: those never start with `?`). */
export const MAYBE_GROUP = '?maybe';
/** Group id of a mission: by what it is, not its index (collapsed groups outlive a build). */
export const missionGroupId = (m: BlueprintMission) => `m:${m.title ?? ''}|${m.record}|${m.generator}`;

export interface FinderView {
  /** Matching rows, sorted. */
  rows: BlueprintRow[];
  /** With a group-by: the rows per group (a row can sit in several character groups). */
  groups: Group[] | null;
  facets: Record<FacetId, FacetValue[]>;
  owned: Record<OwnedFilter, number>;
  /** Of the "missing" ones: maybe owned (an ambiguous owned name could be this blueprint). */
  maybe: number;
  /** Rows in view before any filter. */
  total: number;
}

export interface ViewCtx {
  /** Channels in view (the current one, or all). */
  channels: string[];
  characterName: (id: string) => string;
  /**
   * The owned toggle's "Owned" keeps "maybe owned" rows too (an ambiguous owned name could be
   * this blueprint), and counts them. Missing is unchanged: it still lists them, flagged.
   */
  maybeOwned?: boolean;
}

/** A mission's search text: its title, the factions it pays reputation with and its systems. */
export const missionWords = (m: BlueprintMission): string => [missionTitle(m), ...m.reputation, ...m.systems].join(' ');

/** The search text of the missions of these earn entries (titles, factions, systems), as one text. */
export const missionText = (data: Pick<BlueprintFinder, 'missions'>, earn: BlueprintEarn[] | null): string =>
  (earn ?? [])
    .map((e) => missionOf(data, e))
    .filter((m): m is BlueprintMission => m !== null)
    .map(missionWords)
    .join(' ');

/** Owners on the channels in view and (when set) the picked channels. */
function scoped(r: BlueprintRow, chans: Set<string>): BlueprintOwner[] {
  return r.owners.filter((o) => chans.has(o.channel));
}

/** The rows of these channels: in one of their builds, or owned on one of them. */
export function rowsInView(data: Pick<BlueprintFinder, 'rows'>, chans: ReadonlySet<string>): BlueprintRow[] {
  return (Array.isArray(data.rows) ? data.rows : []).filter((r) => r.channels.some((c) => chans.has(c)) || r.owners.some((o) => chans.has(o.channel)));
}

export function query(data: BlueprintFinder, p: FinderPrefs, ctx: ViewCtx): FinderView {
  const inView = new Set(ctx.channels);
  const picked = new Set(p.channel.filter((c) => inView.has(c)));
  const chans = picked.size ? picked : inView;
  const chars = new Set(p.character);
  const lacking = new Set(p.missing);
  const words = fold(p.search).split(' ').filter(Boolean);
  // Missions count on the channels in view (or picked), like ownership.
  const factionsOf = (list: BlueprintEarn[] | null) => new Set((list ?? []).flatMap((e) => factionIds(missionOf(data, e))));
  const rows = rowsInView(data, inView);

  type Eval = { r: BlueprintRow; score: number; own: BlueprintOwner[]; owners: Set<string>; earn: BlueprintEarn[] | null; factions: Set<string>; byChars: BlueprintOwner[]; pass: Record<FacetId, boolean>; ownedOk: boolean; ownedAny: boolean; maybe: boolean; maybeBy: string[] };
  let evals: Eval[] = [];
  for (const r of rows) {
    const earn = earnFor(r, chans);
    const score = matchScore(r, words, words.length ? missionText(data, earn) : '');
    if (!score) continue;
    const own = scoped(r, chans);
    const byChars = chars.size ? own.filter((o) => chars.has(o.character)) : own;
    const ownedAny = byChars.length > 0;
    const srcs = new Set(byChars.flatMap((o) => o.sources.map(sourceId)));
    const inChan = r.channels.some((c) => chans.has(c)) || own.length > 0;
    const owners = new Set(own.map((o) => o.character));
    const factions = factionsOf(earn);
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
    };
    const maybeBy = ownedAny ? [] : [...new Set(r.maybe.filter((o) => chans.has(o.channel) && (!chars.size || chars.has(o.character))).map((o) => o.character))];
    const maybe = maybeBy.length > 0;
    const ownedOk = p.owned === 'all' || (p.owned === 'owned' ? ownedAny || (!!ctx.maybeOwned && maybe) : !ownedAny);
    evals.push({ r, score, own, owners, earn, factions, byChars, pass, ownedOk, ownedAny, maybe, maybeBy });
  }
  // Letters-in-order matches only when nothing matches as text.
  if (evals.some((e) => e.score >= 2)) evals = evals.filter((e) => e.score >= 2);
  const passAll = (e: Eval, except?: FacetId) => FACETS.every((f) => f === except || e.pass[f]);
  // "Owned" with maybe-owned rows: a character's / channel's number counts the rows it maybe
  // owns too, as the list does (not with a source filter: a maybe has no source).
  const maybeToo = p.owned === 'owned' && !!ctx.maybeOwned && !p.source.length;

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
          const maybeMine = maybeToo && !mine.length && r.maybe.some((o) => o.character === c.id && chans.has(o.channel));
          if (p.owned === 'missing' ? !mine.length : mine.length > 0 || maybeMine) bump(f, c.id);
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
          const maybeHere = maybeToo && !mine.length && r.maybe.some((o) => o.channel === c && (!chars.size || chars.has(o.character)));
          if (p.owned === 'owned' ? mine.length > 0 || maybeHere : p.owned === 'missing' ? inBuild && !mine.length : inBuild || mine.length > 0) bump(f, c);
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

    }
  }
  const owned: Record<OwnedFilter, number> = { all: 0, owned: 0, missing: 0 };
  let maybeN = 0;
  for (const e of evals) {
    if (!passAll(e)) continue;
    owned.all++;
    if (e.ownedAny) owned.owned++;
    else {
      owned.missing++;
      if (ctx.maybeOwned && e.maybe) owned.owned++;
    }
    if (e.maybe) maybeN++;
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
  };
  const facets = {} as Record<FacetId, FacetValue[]>;
  for (const f of FACETS) {
    const ids = new Set([...counts[f].keys(), ...p[f]]);
    if (f === 'character' || f === 'missing') for (const c of data.characters) ids.add(c.id);
    if (f === 'channel') for (const c of ctx.channels) ids.add(c);
    facets[f] = [...ids].map((id) => ({ id, label: labels[f](id), count: counts[f].get(id) ?? 0, on: p[f].includes(id) })).sort(order[f]);
  }

  const hits = evals.filter((e) => e.ownedOk && passAll(e));
  const sorted = sortRows(hits, p, words.length > 0);
  return { rows: sorted.map((e) => e.r), groups: groupRows(sorted, p, ctx, data, evals.filter((e) => passAll(e))), facets, owned, maybe: maybeN, total: rows.length };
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
  ownedAny: boolean;
  /** Not owned: the characters (picked, on the channels in view) who maybe own it. */
  maybeBy: string[];
}

/** Earliest acquired time over the owners in view. */
export function acquired(owners: BlueprintOwner[]): string | null {
  let best: string | null = null;
  for (const o of owners) if (o.acquired && (best === null || o.acquired < best)) best = o.acquired;
  return best;
}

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
  };
  const f = by[p.sort];
  // While searching, the blueprint's own text first, then mission-title hits, then fuzzy ones.
  return [...list].sort((a, b) => (searching ? b.score - a.score : 0) || f(a, b));
}

/** The mission groups of a row: its missions, or the one "none" / "not known" group. */
function missionGroups(data: Pick<BlueprintFinder, 'missions'>, earn: BlueprintEarn[] | null): { id: string; label: string }[] {
  if (earn === null) return [{ id: MISSION_UNKNOWN, label: 'Missions not known' }];
  const out = new Map<string, string>();
  for (const e of earn) {
    const mi = missionOf(data, e);
    if (mi) out.set(missionGroupId(mi), missionTitle(mi));
  }
  if (!out.size) return [{ id: NO_MISSION, label: 'Not from missions' }];
  return [...out].map(([id, label]) => ({ id, label }));
}

/** `all`: the rows that pass every filter but the owned toggle (mission have / need counts). */
function groupRows(list: Sortable[], p: FinderPrefs, ctx: ViewCtx, data: Pick<BlueprintFinder, 'missions'>, all: Sortable[]): Group[] | null {
  if (p.group === 'none') return null;
  const m = new Map<string, Group>();
  const add = (id: string, label: string, r: BlueprintRow) => {
    let g = m.get(id);
    if (!g) m.set(id, (g = { id, label, rows: [] }));
    g.rows.push(r);
  };
  if (p.group === 'mission') {
    for (const e of list) for (const g of missionGroups(data, e.earn)) add(g.id, g.label, e.r);
    for (const g of m.values()) [g.have, g.need] = [0, 0];
    for (const e of all) {
      for (const { id } of missionGroups(data, e.earn)) {
        const g = m.get(id);
        if (!g) continue;
        if (e.ownedAny) g.have = (g.have ?? 0) + 1;
        else g.need = (g.need ?? 0) + 1;
      }
    }
    const last = (g: Group) => (g.id === MISSION_UNKNOWN ? 2 : g.id === NO_MISSION ? 1 : 0);
    return [...m.values()].sort((a, b) => last(a) - last(b) || cmp(a.label, b.label) || cmp(a.id, b.id));
  }
  for (const e of list) {
    if (p.group === 'kind') add(e.r.kind, kindLabel(e.r.kind), e.r);
    else if (p.group === 'manufacturer') add(makerId(e.r), makerLabel(e.r), e.r);
    else {
      const who = [...new Set(e.byChars.map((o) => o.character))];
      // Maybe owned rows (listed under Owned) get their own group, not "Not owned".
      if (!who.length && ctx.maybeOwned && e.maybeBy.length) add(MAYBE_GROUP, 'Maybe owned', e.r);
      else if (!who.length) add('', 'Not owned', e.r);
      for (const c of who) add(c, ctx.characterName(c), e.r);
    }
  }
  const groups = [...m.values()];
  if (p.group === 'kind') groups.sort((a, b) => (KIND_RANK.get(a.id as BlueprintKind) ?? 99) - (KIND_RANK.get(b.id as BlueprintKind) ?? 99));
  else {
    const last = (g: Group) => (g.id === '' || g.id === 'none' ? 2 : g.id === MAYBE_GROUP ? 1 : 0);
    groups.sort((a, b) => last(a) - last(b) || cmp(a.label, b.label));
  }
  return groups;
}
