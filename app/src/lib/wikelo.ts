// Wording and grouping for the Wikelo screen (components/screens/WikeloScreen.svelte).
import type { WikeloAmount, WikeloNeed, WikeloSummary } from '@/lib/contract/types';

export const KIND_LABEL: Record<string, string> = {
  ship: 'Ships and vehicles',
  weapon: 'Weapons',
  armour: 'Armour and suits',
  item: 'Items',
  favour: 'Favours',
};
const KIND_ORDER = ['ship', 'weapon', 'armour', 'item', 'favour'];

/** `110` / `0.5` / `1,540`: whole numbers without decimals, others to two places. */
export function qty(n: number): string {
  if (!Number.isFinite(n)) return '–';
  return Number.isInteger(n) ? n.toLocaleString('en-US') : n.toLocaleString('en-US', { maximumFractionDigits: 2 });
}

/** `110 SCU Savrilium (quality 600+)` / `44 × Pouchweed`. */
export function amountText(a: Pick<WikeloAmount, 'name' | 'amount' | 'unit' | 'min_quality'>): string {
  const base = a.unit === 'SCU' ? `${qty(a.amount)} SCU ${a.name}` : `${qty(a.amount)} × ${a.name}`;
  return a.min_quality !== null && a.min_quality !== undefined ? `${base} (quality ${qty(a.min_quality)}+)` : base;
}

/** `25 min 40 s`, `1 h 5 min`, `70 s`. */
export function durationText(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h) return m ? `${h} h ${m} min` : `${h} h`;
  if (m) return r ? `${m} min ${r} s` : `${m} min`;
  return `${r} s`;
}

/** Trades whose title, rewards or hand-ins hold every word of the search. */
export function filterTrades(trades: WikeloSummary[], search: string): WikeloSummary[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return trades;
  return trades.filter((t) => {
    const hay = [t.title, ...t.rewards, ...t.hand_ins, t.kind].join(' ').toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** The trades in the list's groups, in a fixed order; empty groups left out. */
export function groupTrades(trades: WikeloSummary[]): { kind: string; label: string; trades: WikeloSummary[] }[] {
  const kinds = [...KIND_ORDER, ...new Set(trades.map((t) => t.kind).filter((k) => !KIND_ORDER.includes(k)))];
  return kinds
    .map((kind) => ({ kind, label: KIND_LABEL[kind] ?? kind, trades: trades.filter((t) => t.kind === kind) }))
    .filter((g) => g.trades.length);
}

/** `Once per player`, `3 times per player`, or nothing when there is no limit. */
export function limitText(n: number | null | undefined): string {
  if (n === null || n === undefined) return '';
  return n === 1 ? 'Once per player' : `${n} times per player`;
}

/** Lower-case letters and digits only, for comparing names. */
const bare = (s: string): string => s.toLowerCase().replace(/[^a-z0-9]+/g, '');

/**
 * The trade's title adds nothing beside the reward name: it is the same, or the reward name
 * with a word in front (`Vehicles Polaris` beside `Polaris`). Then the title is not repeated.
 */
export function repeatsName(title: string, name: string): boolean {
  const t = bare(title);
  const n = bare(name);
  return !t || (!!n && (t === n || t.endsWith(n) || n.endsWith(t)));
}

// Trade plan: totals, choice picks and "gathered" ticks ----------------------------------

/** Picked option indexes per choice slot (slot ids from `tradePlan`). */
export type Picks = Record<string, number[]>;

/** One raw material of the whole trade, summed over every hand-in that asks for it. */
export interface TotalRow {
  /** `key|unit`: one row per material and unit. */
  id: string;
  key: string;
  name: string;
  unit: string;
  amount: number;
  min_quality: number | null;
  /** Where it goes ("#173 · substrate", "hand in as is"). */
  uses: string[];
  /** It is in the totals because of a choice the player made. */
  picked: boolean;
}

/** A blueprint slot where the player brings `pick` of the options. */
export interface ChoiceSlot {
  id: string;
  /** The crafted thing the slot belongs to ("Metamaterial Test #188"). */
  owner: string;
  label: string | null;
  pick: number;
  options: WikeloNeed[];
  /** The option indexes in the totals (`pick` of them). */
  chosen: number[];
}

export interface TradePlan {
  rows: TotalRow[];
  choices: ChoiceSlot[];
  /** Crafts at the fabricator, every crafted step together. */
  crafts: number;
  seconds: number;
  crafted: boolean;
}

/**
 * Drops the leading words every name shares ("Metamaterial Test #173" and "… #188" become
 * "#173" and "#188"), so a "for …" line stays short. One name, or nothing left, keeps them whole.
 */
export function shortNames(names: string[]): string[] {
  const distinct = [...new Set(names)];
  if (distinct.length < 2) return names;
  const split = names.map((n) => n.split(/\s+/));
  let common = 0;
  while (split.every((w) => common < w.length - 1 && w[common] === split[0][common])) common++;
  return split.map((w) => w.slice(common).join(' '));
}

/** The picks of a slot: `pick` distinct indexes in range, else the first `pick` options. */
export function chosenOf(picks: Picks, id: string, pick: number, count: number): number[] {
  const want = Math.max(1, Math.min(pick, count));
  const p = picks[id];
  if (Array.isArray(p) && p.length === want && new Set(p).size === want && p.every((i) => Number.isInteger(i) && i >= 0 && i < count)) return p;
  return Array.from({ length: want }, (_, i) => i);
}

/** Picking option `i` of a slot: one-of slots swap, N-of slots drop the oldest pick. */
export function choose(chosen: number[], pick: number, i: number): number[] {
  if (chosen.includes(i)) return chosen;
  return pick <= 1 ? [i] : [...chosen.slice(chosen.length >= pick ? 1 : 0), i];
}

type Leaf = Pick<WikeloAmount, 'key' | 'name' | 'unit' | 'amount' | 'min_quality'>;

/**
 * For a list that is not a trade (the Blueprints page's Plan materials): `roots` names each
 * need's choice slots (`<root>.p0`, default `h<i>`), so a pick stays with its need when the
 * list changes; `uses` names each need on a material's "for" line (default `shortNames`).
 */
export interface PlanOptions {
  roots?: string[];
  uses?: string[];
}

/**
 * The whole trade as a shopping list: every hand-in walked down to raw materials (a slot with
 * a choice adds its picked options, and lists the slot in `choices`), summed per material in
 * the order the recipe names them.
 */
export function tradePlan(handIns: WikeloNeed[], picks: Picks, opts: PlanOptions = {}): TradePlan {
  const rows = new Map<string, TotalRow>();
  const choices: ChoiceSlot[] = [];
  let crafts = 0;
  let seconds = 0;
  const short = opts.uses ?? shortNames(handIns.map((h) => h.name));
  const add = (a: Leaf, use: string, picked: boolean) => {
    const id = `${a.key}|${a.unit}`;
    const r = rows.get(id);
    if (!r) {
      rows.set(id, { id, key: a.key, name: a.name, unit: a.unit, amount: a.amount, min_quality: a.min_quality ?? null, uses: [use], picked });
      return;
    }
    r.amount += a.amount;
    if (a.min_quality !== null && a.min_quality !== undefined) r.min_quality = r.min_quality === null ? a.min_quality : Math.max(r.min_quality, a.min_quality);
    if (!r.uses.includes(use)) r.uses.push(use);
    r.picked ||= picked;
  };
  const walk = (n: WikeloNeed, path: string, hand: string, use: string, picked: boolean) => {
    if (!n.recipe) return add(n, use, picked);
    crafts += n.recipe.crafts;
    seconds += n.recipe.seconds ?? 0;
    n.recipe.parts.forEach((p, j) => {
      const slot = `${path}.p${j}`;
      const partUse = p.label ? `${hand} · ${p.label.toLowerCase()}` : hand;
      if (p.pick >= p.options.length) {
        p.options.forEach((o, k) => walk(o, `${slot}.o${k}`, hand, partUse, picked));
        return;
      }
      const chosen = chosenOf(picks, slot, p.pick, p.options.length);
      choices.push({ id: slot, owner: n.name, label: p.label, pick: p.pick, options: p.options, chosen });
      chosen.forEach((k) => walk(p.options[k], `${slot}.o${k}`, hand, partUse, true));
    });
  };
  handIns.forEach((h, i) => (h.recipe ? walk(h, opts.roots?.[i] ?? `h${i}`, short[i], short[i], false) : add(h, 'hand in as is', false)));
  return { rows: [...rows.values()], choices, crafts, seconds, crafted: handIns.some((h) => !!h.recipe) };
}

/** Every choice slot (with its option count) and every material row any pick could list. */
export function markSpace(handIns: WikeloNeed[]): { slots: Map<string, { pick: number; count: number }>; rows: Set<string> } {
  const slots = new Map<string, { pick: number; count: number }>();
  const rows = new Set<string>();
  const walk = (n: WikeloNeed, path: string) => {
    if (!n.recipe) return void rows.add(`${n.key}|${n.unit}`);
    n.recipe.parts.forEach((p, j) => {
      const slot = `${path}.p${j}`;
      if (p.pick < p.options.length) slots.set(slot, { pick: p.pick, count: p.options.length });
      p.options.forEach((o, k) => walk(o, `${slot}.o${k}`));
    });
  };
  handIns.forEach((h, i) => walk(h, `h${i}`));
  return { slots, rows };
}

/** A short fingerprint of a trade's recipe: saved marks of an older recipe are dropped. */
export function recipeSig(handIns: WikeloNeed[]): string {
  const norm = (n: WikeloNeed): unknown => [n.key, n.amount, n.unit, n.min_quality, n.recipe ? n.recipe.parts.map((p) => [p.label, p.pick, p.options.map(norm)]) : null];
  const s = JSON.stringify(handIns.map(norm));
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(36) + s.length.toString(36);
}

/** What the player marked on one trade: picks per choice slot and gathered material rows. */
export interface TradeMarks {
  picks: Picks;
  got: string[];
}

export const MARKS_PREFIX = 'starorg.wikelo.marks.v1:';
export type MarksStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
const noMarks = (): TradeMarks => ({ picks: {}, got: [] });

/**
 * Saved marks checked against the trade as it is now: a different recipe (`sig`) drops them all;
 * a pick for a slot that is gone or out of range, or a tick for a material no pick can list, is dropped.
 */
export function cleanMarks(raw: unknown, sig: string, handIns: WikeloNeed[]): TradeMarks {
  if (!raw || typeof raw !== 'object') return noMarks();
  const r = raw as { sig?: unknown; picks?: unknown; got?: unknown };
  if (r.sig !== sig) return noMarks();
  const space = markSpace(handIns);
  const picks: Picks = {};
  if (r.picks && typeof r.picks === 'object' && !Array.isArray(r.picks)) {
    for (const [id, v] of Object.entries(r.picks as Record<string, unknown>)) {
      const slot = space.slots.get(id);
      if (!slot || !Array.isArray(v)) continue;
      const ok = chosenOf({ [id]: v as number[] }, id, slot.pick, slot.count);
      if (ok === v) picks[id] = ok;
    }
  }
  const got = Array.isArray(r.got) ? [...new Set(r.got.filter((g): g is string => typeof g === 'string' && space.rows.has(g)))] : [];
  return { picks, got };
}

export function loadMarks(s: MarksStore | null, tradeId: string, sig: string, handIns: WikeloNeed[]): TradeMarks {
  try {
    const v = s?.getItem(MARKS_PREFIX + tradeId);
    return v ? cleanMarks(JSON.parse(v), sig, handIns) : noMarks();
  } catch {
    return noMarks();
  }
}

/** Saves the marks (or forgets them when nothing is marked). Blocked storage keeps them for this session only. */
export function saveMarks(s: MarksStore | null, tradeId: string, sig: string, marks: TradeMarks): void {
  try {
    if (!marks.got.length && !Object.keys(marks.picks).length) s?.removeItem(MARKS_PREFIX + tradeId);
    else s?.setItem(MARKS_PREFIX + tradeId, JSON.stringify({ sig, picks: marks.picks, got: marks.got }));
  } catch {
    /* storage blocked */
  }
}

/** A heading, then one `- <amount>` line per material: the list a player pastes into a note or chat. */
export function listText(heading: string, rows: TotalRow[]): string {
  return [heading, ...rows.map((r) => `- ${amountText(r)}`)].join('\n');
}

/** The trade's list to paste. */
export function copyText(title: string, rows: TotalRow[]): string {
  return listText(`Wikelo: ${title}`, rows);
}

/** `110 SCU` / `44 ×`: the amount without the name. */
export function amountShort(a: Pick<WikeloAmount, 'amount' | 'unit'>): string {
  return a.unit === 'SCU' ? `${qty(a.amount)} SCU` : `${qty(a.amount)} ×`;
}

// Windowed trade list (group headers and rows of two heights) ----------------------------

export type ListItem = { kind: 'head'; key: string; label: string; count: number; top: number; height: number } | { kind: 'trade'; key: string; trade: WikeloSummary; top: number; height: number };

/** The grouped list flattened with each item's top and height. */
export function listLayout(groups: { kind: string; label: string; trades: WikeloSummary[] }[], headH: number, rowH: number): { items: ListItem[]; total: number } {
  const items: ListItem[] = [];
  let top = 0;
  for (const g of groups) {
    items.push({ kind: 'head', key: `g:${g.kind}`, label: g.label, count: g.trades.length, top, height: headH });
    top += headH;
    for (const t of g.trades) {
      items.push({ kind: 'trade', key: t.id, trade: t, top, height: rowH });
      top += rowH;
    }
  }
  return { items, total: top };
}

/** The items to draw for a scroll position: `[first, end)` around the view, `overscan` either side. */
export function listWindow(items: { top: number; height: number }[], scrollTop: number, viewH: number, overscan = 4): { first: number; end: number } {
  if (!items.length) return { first: 0, end: 0 };
  const find = (y: number) => {
    let lo = 0;
    let hi = items.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (items[mid].top <= y) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  };
  const a = find(Math.max(0, scrollTop));
  const b = find(Math.max(0, scrollTop) + Math.max(0, viewH));
  return { first: Math.max(0, a - overscan), end: Math.min(items.length, b + 1 + overscan) };
}

/** The scroll position that shows an item whole, or null when it already is in view. */
export function revealItem(it: { top: number; height: number }, scrollTop: number, viewH: number, pad = 0): number | null {
  if (it.top - pad < scrollTop) return Math.max(0, it.top - pad);
  if (it.top + it.height > scrollTop + viewH) return Math.max(0, it.top + it.height - viewH);
  return null;
}

/** `text` cut into pieces, `hit` where a search word matches (case ignored), for highlighting. */
export function markParts(text: string, search: string): { text: string; hit: boolean }[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length || !text) return [{ text, hit: false }];
  const low = text.toLowerCase();
  const hit = new Array<boolean>(text.length).fill(false);
  for (const w of words) for (let i = low.indexOf(w); i >= 0; i = low.indexOf(w, i + 1)) hit.fill(true, i, i + w.length);
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = out.at(-1);
    if (last && last.hit === hit[i]) last.text += text[i];
    else out.push({ text: text[i], hit: hit[i] });
  }
  return out;
}

/** The trade's name in the list and heading: its rewards, else its title. */
export const tradeName = (t: { rewards: string[]; title: string }): string => (t.rewards.length ? t.rewards.join(', ') : t.title);
