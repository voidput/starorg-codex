/**
 * Blueprints page, the three views (Table, Collection, Plan) over one finder view: the view
 * choice (remembered), whose ownership counts and how sure it is (owned, maybe, not), the
 * collection's progress, the award badge every view shows, the one selection they share, the
 * search highlight, the table's windowing around the expanded row and the Plan's neighbours.
 * Pure, so `npm test` covers it (tests/bpviews.test.ts). The components stay thin.
 */
import type { BlueprintFinder, BlueprintKind, BlueprintOwner, BlueprintRow } from './contract/types.ts';
import { KINDS, SORTS, UNATTRIBUTED, acquired, earnFor, earnId, earnScore, firstDesc, fold, kindLabel, markedAt, type FinderPrefs, type OwnedFilter, type SortKey } from './bpfinder.ts';
import { AWARD_TEXT, routes, searchEntry, type Route } from './bpdetail.ts';

// Views -----------------------------------------------------------------------------------------

export type BpView = 'table' | 'collection' | 'plan';

export const VIEWS: { id: BpView; label: string; hint: string }[] = [
  { id: 'table', label: 'Table', hint: 'Table view: every blueprint in one sortable table' },
  { id: 'collection', label: 'Collection', hint: 'Collection view: what you own, by category' },
  { id: 'plan', label: 'Plan', hint: 'Plan view: how to get one blueprint' },
];

/** The view picked last, kept per viewer (not per channel): the page opens in it. */
export const VIEW_KEY = 'starorg.blueprints.view.v1';
export type ViewStore = Pick<Storage, 'getItem' | 'setItem'>;

export const parseView = (raw: string | null | undefined): BpView => (VIEWS.some((v) => v.id === raw) ? (raw as BpView) : 'table');

/** The remembered view; Table when none is stored, the value is unknown or storage is blocked. */
export function loadView(s: ViewStore | null): BpView {
  try {
    return parseView(s?.getItem(VIEW_KEY));
  } catch {
    return 'table';
  }
}

export function saveView(s: ViewStore | null, v: BpView): void {
  try {
    s?.setItem(VIEW_KEY, v);
  } catch {
    /* storage blocked: the view is kept for this session only */
  }
}

/** The page's three modes, the finder's owned filter: All, Owned, Not owned ("maybe" counts as Not owned). */
export const MODES: { id: OwnedFilter; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'owned', label: 'Owned' },
  { id: 'missing', label: 'Not owned' },
];

// Ownership -------------------------------------------------------------------------------------

/** Whose ownership counts: the owners' channels in view and the picked characters (none = any). */
export interface OwnCtx {
  ownerChans: ReadonlySet<string>;
  chars: readonly string[];
}

/** Owned by the counted characters; else maybe (an owned name several blueprints have); else none. */
export type OwnState = 'owned' | 'maybe' | 'none';

const counted = (c: OwnCtx) => (o: BlueprintOwner) => c.ownerChans.has(o.channel) && (!c.chars.length || c.chars.includes(o.character));

export function ownState(r: BlueprintRow, c: OwnCtx): OwnState {
  const ok = counted(c);
  if (r.owners.some(ok)) return 'owned';
  return r.maybe.some(ok) ? 'maybe' : 'none';
}

/** One character's hold on a blueprint (sure or maybe) on the channels in view. */
export interface CharOwner {
  id: string;
  name: string;
  channels: string[];
  sources: string[];
  acquired: string | null;
  /** Channels where the player marked it by hand, and when. */
  markedOn: string[];
  marked: string | null;
  favorite: boolean;
  /** Its ownership counts (picked, or no character is picked). */
  picked: boolean;
  /** Only maybe: an owned name of theirs could be this blueprint or another one. */
  maybe: boolean;
}

/** Characters who own a blueprint, then those who maybe own it (and do not surely own it). */
export function ownersOf(r: BlueprintRow, c: OwnCtx & { charName: (id: string) => string }): CharOwner[] {
  const per = (list: BlueprintOwner[], maybe: boolean) => {
    const m = new Map<string, BlueprintOwner[]>();
    for (const o of list) if (c.ownerChans.has(o.channel)) m.set(o.character, [...(m.get(o.character) ?? []), o]);
    return [...m].map(([id, os]) => ({
      id,
      name: c.charName(id),
      channels: [...new Set(os.map((o) => o.channel))],
      sources: [...new Set(os.flatMap((o) => o.sources))],
      acquired: acquired(os),
      markedOn: os.filter((o) => o.sources.includes('manual')).map((o) => o.channel),
      marked: markedAt(os),
      favorite: os.some((o) => o.favorite),
      picked: !c.chars.length || c.chars.includes(id),
      maybe,
    }));
  };
  const sure = per(r.owners, false);
  return [...sure, ...per(r.maybe, true).filter((m) => !sure.some((s) => s.id === m.id))];
}

/**
 * "I own this": the characters that can be marked as owner of `r` on `channel` (known there and
 * not a sure owner yet; only the picked ones while some are picked), or why there is none.
 */
export function markable(data: Pick<BlueprintFinder, 'characters'>, r: BlueprintRow, channel: string, picked: readonly string[]): { who: string[]; why: string | null } {
  // An owned name that is no blueprint of a read build: nothing exact to mark.
  if (r.record === null) return { who: [], why: null };
  if (!r.channels.includes(channel)) return { who: [], why: `This blueprint is not in ${channel}'s build${r.channels.length ? ` (only ${r.channels.join(', ')})` : ''}.` };
  const known = data.characters.filter((c) => c.id !== UNATTRIBUTED && c.channels.includes(channel)).map((c) => c.id);
  if (!known.length) return { who: [], why: `No character is known on ${channel} yet: the app reads them from the game's log. Log in to the game once, then come back.` };
  const mine = new Set(r.owners.filter((o) => o.channel === channel).map((o) => o.character));
  const ask = known.filter((c) => !picked.length || picked.includes(c));
  if (!ask.length) return { who: [], why: `The character picked under Ownership is not known on ${channel}.` };
  return { who: ask.filter((c) => !mine.has(c)), why: null };
}

/** First letter of a character name, for its chip. */
export const initial = (name: string) => (name.trim()[0] ?? '?').toUpperCase();

// Progress --------------------------------------------------------------------------------------

export interface Tally {
  total: number;
  owned: number;
  /** Maybe owned: counted as not owned. */
  maybe: number;
}

export interface Progress extends Tally {
  kinds: (Tally & { kind: BlueprintKind; label: string })[];
}

/** Owned / maybe / total over these rows, and per category (categories with rows, in the usual order). */
export function progress(rows: readonly BlueprintRow[], c: OwnCtx): Progress {
  const by = new Map<BlueprintKind, Tally>();
  const all: Tally = { total: 0, owned: 0, maybe: 0 };
  for (const r of rows) {
    const s = ownState(r, c);
    let t = by.get(r.kind);
    if (!t) by.set(r.kind, (t = { total: 0, owned: 0, maybe: 0 }));
    for (const x of [t, all]) {
      x.total++;
      if (s === 'owned') x.owned++;
      else if (s === 'maybe') x.maybe++;
    }
  }
  return { ...all, kinds: KINDS.filter((k) => by.has(k.id)).map((k) => ({ kind: k.id, label: k.label, ...by.get(k.id)! })) };
}

/** "10 owned · 4 maybe" (maybe only when there is one). */
export const tallyText = (t: Pick<Tally, 'owned' | 'maybe'>) => `${t.owned} owned${t.maybe ? ` · ${t.maybe} maybe` : ''}`;

/** Whole percent, 0 for an empty total. */
export const pct = (n: number, total: number) => (total > 0 ? Math.round((n / total) * 100) : 0);

// How to get it ---------------------------------------------------------------------------------

/** The badge tones: the three kinds of award, no mission, or missions not known. */
export type AwardTone = 'guaranteed' | 'pool' | 'chance' | 'none' | 'unknown';

/** "Where from" filter chips: the finder's `earn` facet ids, in the badges' words. */
export const WHERE_FROM: { id: string; tone: AwardTone; label: string }[] = [
  { id: 'guaranteed', tone: 'guaranteed', label: 'Guaranteed' },
  { id: 'pool', tone: 'pool', label: 'From a pool' },
  { id: 'chance', tone: 'chance', label: 'By chance' },
  { id: 'none', tone: 'none', label: 'No known mission' },
  { id: 'unknown', tone: 'unknown', label: 'Missions not known' },
];

/** The award badge of a route (or of none): its tone, short label and the sentence for its tooltip. */
export function awardTag(r: Route | null, known = true): { tone: AwardTone; label: string; hint: string } {
  if (!known) return { tone: 'unknown', label: 'Not known', hint: "This build's contracts have not been read: its missions are not known." };
  if (!r) return { tone: 'none', label: 'No known mission', hint: 'No mission awards it: a shop, a starter set or an event, for example.' };
  const e = r.earn;
  if (e.award === 'guaranteed') return { tone: 'guaranteed', label: 'Guaranteed', hint: AWARD_TEXT.guaranteed.text };
  if (e.award === 'guaranteed-pool') return { tone: 'pool', label: `Pool · 1 of ${e.pool}`, hint: AWARD_TEXT['guaranteed-pool'].text };
  return { tone: 'chance', label: /%\s*$/.test(e.odds) ? `Chance · ${e.odds.trim()}` : 'Chance', hint: AWARD_TEXT.chance.text };
}

/** "17%", "<1%", or null when the chance is not known. */
export const chanceText = (p: number | null) => (p === null ? null : p > 0 && p < 0.005 ? '<1%' : `${Math.round(p * 100)}%`);

/**
 * The way to get a row the views show: while searching, the mission the search found it by;
 * else the best bet. `known` is false when its missions are not known.
 */
export function shownRoute(data: Pick<BlueprintFinder, 'missions'>, r: BlueprintRow, search: string, chans: ReadonlySet<string>): { route: Route | null; known: boolean; via: boolean } {
  const all = routes(data, r, chans);
  if (all === null) return { route: null, known: false, via: false };
  const hit = searchEntry(data, r, search, chans);
  const viaRoute = hit ? all.find((x) => x.earn === hit.earn) : undefined;
  return viaRoute ? { route: viaRoute, known: true, via: true } : { route: all[0] ?? null, known: true, via: false };
}

/** Missions of a row on these channels (distinct), null when not known. */
export function missionsOf(r: BlueprintRow, chans: ReadonlySet<string>): number | null {
  const e = earnFor(r, chans);
  return e === null ? null : new Set(e.map((x) => x.mission)).size;
}

// The selection ---------------------------------------------------------------------------------

/** One selected blueprint for every view: kept while the list holds its key, else none (never kept hidden). */
export const keepSelection = (keys: ReadonlySet<string>, sel: string | null): string | null => (sel !== null && keys.has(sel) ? sel : null);

/** Arrow keys in a list: the next / previous key (from none: the first / last), clamped. */
export function stepKey(rows: readonly Pick<BlueprintRow, 'key'>[], from: string | null, delta: number): string | null {
  if (!rows.length) return null;
  const i = from === null ? -1 : rows.findIndex((r) => r.key === from);
  const n = i < 0 ? (delta > 0 ? 0 : rows.length - 1) : Math.max(0, Math.min(rows.length - 1, i + delta));
  return rows[n]!.key;
}

// Table -----------------------------------------------------------------------------------------

/** The table's sortable columns: the header says the sort's name (the Sort control uses the same). */
export const COLUMNS: { id: string; sort: SortKey; num?: boolean; wide?: boolean }[] = [
  { id: 'name', sort: 'name' },
  { id: 'type', sort: 'kind', wide: true },
  { id: 'owners', sort: 'owners' },
  { id: 'best', sort: 'best' },
  { id: 'missions', sort: 'missions', num: true, wide: true },
];
export const sortLabel = (k: SortKey) => SORTS.find((s) => s.id === k)?.label ?? k;

/** aria-sort of a column. */
export const ariaSort = (p: Pick<FinderPrefs, 'sort' | 'desc'>, k: SortKey): 'ascending' | 'descending' | 'none' => (p.sort !== k ? 'none' : p.desc ? 'descending' : 'ascending');

/** A header click: the same column flips the direction, another sorts by it (most first for Owned by and Acquired). */
export const sortBy = (p: Pick<FinderPrefs, 'sort' | 'desc'>, k: SortKey): Pick<FinderPrefs, 'sort' | 'desc'> => (p.sort === k ? { sort: k, desc: !p.desc } : { sort: k, desc: firstDesc(k) });

/**
 * A windowed list of `rowH` rows where the row at `gapAfter` is followed by `gapH` more pixels
 * (the table's expanded row): the rows to draw for this scroll position, `overscan` either side.
 */
export function gapWindow(scrollTop: number, viewH: number, rowH: number, total: number, gapAfter: number, gapH: number, overscan = 6): { first: number; end: number } {
  if (total <= 0 || rowH <= 0) return { first: 0, end: 0 };
  const at = (y: number) => {
    const g = gapAfter >= 0 ? (gapAfter + 1) * rowH : Infinity;
    if (y < g) return Math.floor(y / rowH);
    if (y < g + gapH) return gapAfter;
    return Math.floor((y - gapH) / rowH);
  };
  const top = Math.max(0, scrollTop);
  const first = Math.max(0, at(top) - overscan);
  const end = Math.min(total, at(top + Math.max(0, viewH)) + 1 + overscan);
  // The expanded row is always drawn with its detail: its height is measured from the DOM.
  return { first: Math.min(first, end), end };
}

/** Top of row `i` in such a list. */
export const gapTop = (i: number, rowH: number, gapAfter: number, gapH: number) => i * rowH + (gapAfter >= 0 && i > gapAfter ? gapH : 0);

/**
 * The scroll position that shows row `i` (`start`: at the top, as when it opens; `nearest`: only
 * if it is out of view), or null when nothing needs to move. `headH` is the sticky header.
 */
export function gapReveal(i: number, rowH: number, gapAfter: number, gapH: number, scrollTop: number, viewH: number, headH: number, how: 'start' | 'nearest'): number | null {
  if (i < 0 || rowH <= 0) return null;
  const top = gapTop(i, rowH, gapAfter, gapH);
  if (how === 'start') return top === scrollTop ? null : top;
  const visible = viewH - headH;
  if (top < scrollTop) return top;
  if (top + rowH > scrollTop + visible) return Math.max(0, top + rowH - visible);
  return null;
}

// Plan ------------------------------------------------------------------------------------------

/**
 * The other blueprints of a blueprint's type (its category when it has none), on the channels
 * in view: the ones still to get first (not owned, then maybe), surest to get first, then owned.
 */
export function relatives(rows: readonly BlueprintRow[], r: BlueprintRow, c: OwnCtx, earnChans: ReadonlySet<string>): BlueprintRow[] {
  const same = (x: BlueprintRow) => x.key !== r.key && x.kind === r.kind && (r.type_label === null || x.type_label === r.type_label);
  const rank = (x: BlueprintRow) => ({ none: 0, maybe: 1, owned: 2 })[ownState(x, c)];
  return rows
    .filter(same)
    .map((x) => ({ x, k: rank(x), s: earnScore(earnFor(x, earnChans)) }))
    .sort((a, b) => a.k - b.k || b.s - a.s || a.x.name.localeCompare(b.x.name, 'en', { sensitivity: 'base', numeric: true }))
    .map((e) => e.x);
}

/** "Shield", else the category ("Armor"): what `relatives` share. */
export const relativesLabel = (r: BlueprintRow) => r.type_label ?? kindLabel(r.kind);

/** The Plan's summary with nothing selected: what the list holds by ownership and by how sure. */
export function listSummary(rows: readonly BlueprintRow[], c: OwnCtx, earnChans: ReadonlySet<string>): Tally & { from: Record<string, number> } {
  const t = progress(rows, c);
  const from: Record<string, number> = Object.fromEntries(WHERE_FROM.map((w) => [w.id, 0]));
  for (const r of rows) {
    const id = earnId(earnFor(r, earnChans));
    from[id] = (from[id] ?? 0) + 1;
  }
  return { total: t.total, owned: t.owned, maybe: t.maybe, from };
}

// Search highlight ------------------------------------------------------------------------------

/**
 * `text` folded as the search folds it (accents dropped, lower case, other signs a space), with
 * where in `text` each folded character starts and ends, so a hit maps back onto the text.
 */
function foldMap(text: string): { low: string; at: number[]; to: number[] } {
  let low = '';
  const at: number[] = [];
  const to: number[] = [];
  let i = 0;
  for (const ch of text) {
    for (const c of fold(ch) || ' ') {
      low += c;
      at.push(i);
      to.push(i + ch.length);
    }
    i += ch.length;
  }
  return { low, at, to };
}

/**
 * `text` cut into plain and matching pieces for the search's words, folded the way the search
 * folds them (case and accents ignored: "seve" marks "Sève"), merged where they overlap.
 */
export function highlight(text: string, search: string): { t: string; hit: boolean }[] {
  const ws = fold(search).split(' ').filter(Boolean);
  if (!ws.length || !text) return [{ t: text, hit: false }];
  const { low, at: from, to } = foldMap(text);
  const spans: [number, number][] = [];
  for (const w of ws) for (let i = low.indexOf(w); i >= 0; i = low.indexOf(w, i + w.length)) spans.push([from[i]!, to[i + w.length - 1]!]);
  if (!spans.length) return [{ t: text, hit: false }];
  spans.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const s of spans) {
    const last = merged.at(-1);
    if (last && s[0] <= last[1]) last[1] = Math.max(last[1], s[1]);
    else merged.push([...s]);
  }
  const out: { t: string; hit: boolean }[] = [];
  let at = 0;
  for (const [a, b] of merged) {
    if (a > at) out.push({ t: text.slice(at, a), hit: false });
    out.push({ t: text.slice(a, b), hit: true });
    at = b;
  }
  if (at < text.length) out.push({ t: text.slice(at), hit: false });
  return out;
}

// What the components share -----------------------------------------------------------------------

/** The finder's state every view reads (built once per change in BlueprintFinder.svelte). */
export interface FinderCtx extends OwnCtx {
  data: BlueprintFinder;
  search: string;
  mode: OwnedFilter;
  /** Channels whose missions count (in view, or picked). */
  earnChans: ReadonlySet<string>;
  scopeAll: boolean;
  /** Channels in view whose game data has been read. */
  readChannels: readonly string[];
  /** The page's channel. */
  channel: string;
  devOn: boolean;
  /** "Missing for" characters (a maybe owned blueprint of theirs is flagged). */
  missing: readonly string[];
  charName: (id: string) => string;
  rowOf: (key: string) => BlueprintRow | undefined;
  missionsBy: ReadonlyMap<number, readonly string[]>;
  /** The blueprint that stays listed while it is open ([`ViewCtx.keep`]). */
  keep?: string | null;
  /** Mark `key` as owned by hand on `channel`, or take the mark back. */
  setOwned?: (key: string, character: string, owned: boolean, channel: string) => void;
}
