/**
 * The Shops screen as pure functions: category labels and order, the file-age line, the shop
 * list search and system filter, the item filter and grouping, and the item search's deal sort.
 * The data comes from `shop_inventory`, `shop_items` and `shop_item_search` (UEX files;
 * categories, record links and the item matching in Rust, `starorg_mcp::shops`).
 */
import type { ItemRecord, ShopCategory, ShopDirectory, ShopItemMatch, ShopItemOffer, ShopItemRow, ShopItems, ShopSummary } from './contract/types';

/** Display order, as the Rust `ShopCategory::ALL`. */
export const CATEGORY_ORDER: readonly ShopCategory[] = ['fps-weapons', 'fps-attachments', 'armour', 'ship-weapons', 'missiles', 'ship-components', 'mining', 'consumables', 'other'];

export const CATEGORY_LABEL: Record<ShopCategory, string> = {
  'fps-weapons': 'FPS weapons',
  'fps-attachments': 'FPS attachments',
  armour: 'Armour & clothing',
  'ship-weapons': 'Ship weapons',
  missiles: 'Missiles & torpedoes',
  'ship-components': 'Ship components',
  mining: 'Mining & salvage',
  consumables: 'Consumables',
  other: 'Other',
};

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** "UEX data from 21 Nov" (with the year when it is not this year's); null without a date. */
export function uexAgeText(fetched: string | null | undefined, now: Date = new Date()): string | null {
  if (!fetched) return null;
  const d = new Date(fetched);
  if (Number.isNaN(d.getTime())) return null;
  const year = d.getUTCFullYear() === now.getUTCFullYear() ? '' : ` ${d.getUTCFullYear()}`;
  return `UEX data from ${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}${year}`;
}

/** Whole days between the fetch and `now`; null without a date. */
export function uexAgeDays(fetched: string | null | undefined, now: Date = new Date()): number | null {
  if (!fetched) return null;
  const t = new Date(fetched).getTime();
  return Number.isNaN(t) ? null : Math.max(0, Math.floor((now.getTime() - t) / 86_400_000));
}

const words = (s: string): string[] => s.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean);

/** Every word of the query is the start of a word of the text (or inside it, for 3+ letters). */
export function matchesWords(text: string, query: string): boolean {
  const q = words(query);
  if (!q.length) return true;
  const hay = text.toLowerCase();
  const tw = words(text);
  return q.every((w) => tw.some((t) => t.startsWith(w)) || (w.length >= 3 && hay.includes(w)));
}

export interface ShopListGroup {
  system: string;
  places: { name: string; shops: ShopSummary[] }[];
  count: number;
}

/** The left list: systems, places and shops matching the search (shop, place or system words) and the system filter (`''` = all). */
export function filterShops(dir: ShopDirectory | null, query: string, system: string): ShopListGroup[] {
  const systems = Array.isArray(dir?.systems) ? dir.systems : [];
  const out: ShopListGroup[] = [];
  for (const s of systems) {
    if (system && s.name !== system) continue;
    const places = [];
    let count = 0;
    for (const p of Array.isArray(s.locations) ? s.locations : []) {
      const shops = (Array.isArray(p.shops) ? p.shops : []).filter((x) => matchesWords(`${x.name} ${p.name} ${s.name}`, query));
      if (shops.length) {
        places.push({ name: p.name, shops });
        count += shops.length;
      }
    }
    if (places.length) out.push({ system: s.name, places, count });
  }
  return out;
}

/** The first shop of the list (selected when nothing is). */
export const firstShop = (groups: ShopListGroup[]): ShopSummary | null => groups[0]?.places[0]?.shops[0] ?? null;

/** Whether a shop id is in the list. */
export const hasShop = (groups: ShopListGroup[], id: number | null): boolean => id !== null && groups.some((g) => g.places.some((p) => p.shops.some((s) => s.id === id)));

/** Rows matching the text filter (game name, UEX name, class name). */
export function textFiltered(items: ShopItemRow[] | null | undefined, query: string): ShopItemRow[] {
  const list = Array.isArray(items) ? items : [];
  return query.trim() ? list.filter((i) => matchesWords(`${i.name} ${i.uex_name ?? ''} ${i.record?.class_name ?? ''}`, query)) : list;
}

/** The chip row: categories with their row counts, in display order. */
export function categoryChips(items: readonly { category: ShopCategory }[]): { category: ShopCategory; label: string; count: number }[] {
  const n = new Map<ShopCategory, number>();
  for (const i of items) n.set(i.category, (n.get(i.category) ?? 0) + 1);
  return CATEGORY_ORDER.filter((c) => n.has(c)).map((c) => ({ category: c, label: CATEGORY_LABEL[c], count: n.get(c) ?? 0 }));
}

export interface ItemGroup {
  category: ShopCategory;
  label: string;
  items: ShopItemRow[];
}

/** Rows by category (display order), each group by name; `category` null = every category. */
export function groupItems(items: ShopItemRow[], category: ShopCategory | null): ItemGroup[] {
  const by = new Map<ShopCategory, ShopItemRow[]>();
  for (const i of items) {
    if (category && i.category !== category) continue;
    const g = by.get(i.category);
    if (g) g.push(i);
    else by.set(i.category, [i]);
  }
  return CATEGORY_ORDER.filter((c) => by.has(c)).map((c) => ({
    category: c,
    label: CATEGORY_LABEL[c],
    items: [...(by.get(c) ?? [])].sort((a, b) => a.name.localeCompare(b.name, 'en')),
  }));
}

/** The left column: every shop by place, or the item search. */
export type ShopsMode = 'shops' | 'items';
/** An item's shops: where to buy it (shops that sell it) or where to sell it (shops that pay for it). */
export type ItemDeal = 'buy' | 'sell';

/**
 * An item's shops for the deal and the system filter (`''` = all): `buy` keeps the shops with a buy
 * price, cheapest first; `sell` the shops that pay for it, best price first. Ties keep the given order
 * (the backend's: cheapest buy, then system, place and shop).
 */
export function dealOffers(offers: ShopItemOffer[] | null | undefined, deal: ItemDeal, system: string): ShopItemOffer[] {
  const list = (Array.isArray(offers) ? offers : []).filter((o) => !system || o.system === system);
  if (deal === 'buy') return list.filter((o) => o.price_buy !== null).sort((a, b) => (a.price_buy ?? 0) - (b.price_buy ?? 0));
  return list.filter((o) => o.price_sell !== null).sort((a, b) => (b.price_sell ?? 0) - (a.price_sell ?? 0));
}

/** "3 shops sell it from 5,208 aUEC · 1 buys it": an item's line in the search list. */
export function itemMatchLine(m: ShopItemMatch, price: (v: number) => string): string {
  const sell = m.sold_at ? `${m.sold_at} ${m.sold_at === 1 ? 'shop sells' : 'shops sell'} it${m.min_buy !== null ? ` from ${price(m.min_buy)}` : ''}` : 'No shop sells it';
  const buy = m.bought_at ? ` · ${m.bought_at} buy${m.bought_at === 1 ? 's' : ''} it` : '';
  return sell + buy;
}

/** "Where to buy FS-9" for the command palette; null without text. */
export const whereToBuyLabel = (typed: string): string | null => (typed.trim() ? `Where to buy “${typed.trim()}”` : null);

/** "Prices from 21 Nov" (with the year when it is not this year's); null without a date. */
export function priceAgeText(fetched: string | null | undefined, now: Date = new Date()): string | null {
  const t = uexAgeText(fetched, now);
  return t ? t.replace('UEX data from', 'Prices from') : null;
}

// ---------------------------------------------------------------------------------------------
// Items mode: one row per shop offer (every shop's rows, flattened), one search over item, shop,
// place and system, the system / deal / category filters, a sort, and the per-item comparison.

/** One shop's row for an item, with the shop's place: a row of the Items table. */
export interface OfferRow {
  /** `terminal/index`, unique over the table. */
  id: string;
  /** Same item across shops: the record's class name when linked, else `uex:` and the lower-case name (as `ShopItemMatch.key`). */
  key: string;
  name: string;
  uex_name: string | null;
  category: ShopCategory;
  record: ItemRecord | null;
  terminal: number;
  shop: string;
  location: string;
  system: string | null;
  not_on_live: boolean;
  price_buy: number | null;
  price_sell: number | null;
  updated: string | null;
  stale: boolean;
  /** Lower-case search text and its words (item, UEX name, shop, place, system, category). */
  hay: string;
  hayWords: string[];
}

/** The same item in every shop: the class name when linked, else the UEX name. */
export const offerKey = (i: Pick<ShopItemRow, 'name' | 'record'>): string => i.record?.class_name ?? `uex:${i.name.toLowerCase()}`;

/** Every shop's rows as one flat list (shops without a summary are left out). */
export function offerRows(all: readonly (ShopItems | null | undefined)[]): OfferRow[] {
  const out: OfferRow[] = [];
  for (const s of all) {
    const shop = s?.shop;
    if (!shop) continue;
    const items = Array.isArray(s.items) ? s.items : [];
    items.forEach((i, k) => {
      const text = `${i.name} ${i.uex_name ?? ''} ${shop.name} ${shop.location} ${shop.system ?? ''} ${CATEGORY_LABEL[i.category] ?? ''}`;
      out.push({
        id: `${shop.id}/${k}`,
        key: offerKey(i),
        name: i.name,
        uex_name: i.uex_name,
        category: i.category,
        record: i.record,
        terminal: shop.id,
        shop: shop.name,
        location: shop.location,
        system: shop.system,
        not_on_live: shop.not_on_live,
        price_buy: i.price_buy,
        price_sell: i.price_sell,
        updated: i.updated,
        stale: i.stale,
        hay: text.toLowerCase(),
        hayWords: words(text),
      });
    });
  }
  return out;
}

/** The search box's words (lower case). */
export const queryWords = (q: string): string[] => words(q);

/** Whether a row matches every query word (as `matchesWords`, on the row's prepared text). */
export function offerMatches(r: Pick<OfferRow, 'hay' | 'hayWords'>, q: readonly string[]): boolean {
  return q.every((w) => r.hayWords.some((t) => t.startsWith(w)) || (w.length >= 3 && r.hay.includes(w)));
}

/** Rows the search and the system filter (`''` = all) keep: the base the deal counts and chips count on. */
export function searchOffers(rows: readonly OfferRow[], query: string, system: string): OfferRow[] {
  const q = words(query);
  if (!q.length && !system) return rows as OfferRow[];
  return rows.filter((r) => (!system || r.system === system) && (!q.length || offerMatches(r, q)));
}

/** All offers, offers to buy (the shop sells it), offers to sell (the shop pays for it). */
export type OfferDeal = 'all' | 'buy' | 'sell';

export const dealOk = (r: Pick<OfferRow, 'price_buy' | 'price_sell'>, deal: OfferDeal): boolean =>
  deal === 'all' || (deal === 'buy' ? r.price_buy !== null : r.price_sell !== null);

export function dealCounts(rows: readonly OfferRow[]): Record<OfferDeal, number> {
  let buy = 0;
  let sell = 0;
  for (const r of rows) {
    if (r.price_buy !== null) buy++;
    if (r.price_sell !== null) sell++;
  }
  return { all: rows.length, buy, sell };
}

/** Distinct items among the rows. */
export const itemCount = (rows: readonly Pick<OfferRow, 'key'>[]): number => new Set(rows.map((r) => r.key)).size;

export type OfferSort = 'item' | 'shop' | 'place' | 'buy' | 'sell' | 'updated';

const collator = new Intl.Collator('en', { sensitivity: 'base', numeric: true });
const BIG = Number.MAX_SAFE_INTEGER;
const buyOf = (r: OfferRow) => r.price_buy ?? BIG;
const sellOf = (r: OfferRow) => r.price_sell ?? -1;

/**
 * The table's order. `dir` 1 is each column's natural order: names A to Z, "You pay" cheapest
 * first, "Shop pays" best price first, "Updated" newest first; -1 reverses it. Within one item
 * (sort by item) the best offer for the deal comes first: the highest pay to sell, else the
 * cheapest buy. Missing prices go last either way.
 */
export function sortOffers(rows: readonly OfferRow[], sort: OfferSort, dir: 1 | -1, deal: OfferDeal): OfferRow[] {
  const byItem = (a: OfferRow, b: OfferRow) => collator.compare(a.name, b.name) || (a.key < b.key ? -1 : a.key > b.key ? 1 : 0);
  const best = (a: OfferRow, b: OfferRow) => (deal === 'sell' ? sellOf(b) - sellOf(a) : buyOf(a) - buyOf(b));
  const nullsLast = (x: unknown, y: unknown, c: number) => (x === null ? (y === null ? 0 : 1) : y === null ? -1 : c * dir);
  const cmp = (a: OfferRow, b: OfferRow): number => {
    switch (sort) {
      case 'item':
        return byItem(a, b) * dir || best(a, b) || collator.compare(a.shop, b.shop);
      case 'shop':
        return (collator.compare(a.shop, b.shop) || byItem(a, b)) * dir;
      case 'place':
        return (collator.compare(a.system ?? '', b.system ?? '') || collator.compare(a.location, b.location) || collator.compare(a.shop, b.shop) || byItem(a, b)) * dir;
      case 'buy':
        return nullsLast(a.price_buy, b.price_buy, (a.price_buy ?? 0) - (b.price_buy ?? 0)) || byItem(a, b);
      case 'sell':
        return nullsLast(a.price_sell, b.price_sell, (b.price_sell ?? 0) - (a.price_sell ?? 0)) || byItem(a, b);
      case 'updated':
        return nullsLast(a.updated, b.updated, (b.updated ?? '').localeCompare(a.updated ?? '')) || byItem(a, b);
    }
  };
  return [...rows].sort(cmp);
}

/** `aria-sort` of a column: the natural order of the price and date columns is descending for "Shop pays" and "Updated". */
export function ariaSort(col: OfferSort, sort: OfferSort, dir: 1 | -1): 'ascending' | 'descending' | 'none' {
  if (col !== sort) return 'none';
  const natural = col === 'sell' || col === 'updated' ? -1 : 1;
  return natural * dir > 0 ? 'ascending' : 'descending';
}

/**
 * The rows that are the item's cheapest buy and its best sell among the given rows, only where
 * two or more shops quote it (one shop is neither cheap nor dear). Ties mark every tied row.
 */
export function bestMarks(rows: readonly OfferRow[]): { cheapest: Set<string>; paysMost: Set<string> } {
  const by = new Map<string, OfferRow[]>();
  for (const r of rows) {
    const g = by.get(r.key);
    if (g) g.push(r);
    else by.set(r.key, [r]);
  }
  const cheapest = new Set<string>();
  const paysMost = new Set<string>();
  for (const list of by.values()) {
    const b = list.filter((r) => r.price_buy !== null);
    if (b.length > 1) {
      const m = Math.min(...b.map((r) => r.price_buy as number));
      for (const r of b) if (r.price_buy === m) cheapest.add(r.id);
    }
    const s = list.filter((r) => r.price_sell !== null);
    if (s.length > 1) {
      const m = Math.max(...s.map((r) => r.price_sell as number));
      for (const r of s) if (r.price_sell === m) paysMost.add(r.id);
    }
  }
  return { cheapest, paysMost };
}

/** One item across shops: where to buy it (cheapest first), where to sell it (best first), and what the cheapest buy saves on the dearest. */
export function compareItem(rows: readonly OfferRow[], key: string): { buy: OfferRow[]; sell: OfferRow[]; saving: number | null } {
  const all = rows.filter((r) => r.key === key);
  const buy = all.filter((r) => r.price_buy !== null).sort((a, b) => (a.price_buy as number) - (b.price_buy as number) || collator.compare(a.shop, b.shop));
  const sell = all.filter((r) => r.price_sell !== null).sort((a, b) => (b.price_sell as number) - (a.price_sell as number) || collator.compare(a.shop, b.shop));
  const saving = buy.length > 1 ? (buy[buy.length - 1].price_buy as number) - (buy[0].price_buy as number) : null;
  return { buy, sell, saving: saving && saving > 0 ? saving : null };
}

/** Text split into the parts a query word matches (case-insensitive) and the rest, for highlighting. */
export function highlightParts(text: string, query: string): { text: string; hit: boolean }[] {
  const q = words(query);
  if (!q.length || !text) return [{ text, hit: false }];
  const lower = text.toLowerCase();
  const marks = new Array<boolean>(text.length).fill(false);
  for (const w of q) {
    let at = lower.indexOf(w);
    while (at >= 0) {
      for (let i = at; i < at + w.length; i++) marks[i] = true;
      at = lower.indexOf(w, at + w.length);
    }
  }
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = out[out.length - 1];
    if (last && last.hit === marks[i]) last.text += text[i];
    else out.push({ text: text[i], hit: marks[i] });
  }
  return out;
}

/**
 * The rows a windowed table with one open (taller) row draws: `[first, end)` with `overscan`
 * rows either side, and the spacer heights above and below. `open` is the open row's index
 * (-1 = none) and `extra` the height its detail adds under it.
 */
export function offerWindow(
  scrollTop: number,
  viewHeight: number,
  rowHeight: number,
  total: number,
  open = -1,
  extra = 0,
  overscan = 6,
): { first: number; end: number; before: number; after: number } {
  if (total <= 0 || rowHeight <= 0) return { first: 0, end: 0, before: 0, after: 0 };
  const gap = open >= 0 && open < total ? Math.max(0, extra) : 0;
  const top = (i: number) => i * rowHeight + (gap && i > open ? gap : 0);
  const at = (y: number) => {
    if (!gap || y < (open + 1) * rowHeight) return Math.floor(Math.max(0, y) / rowHeight);
    if (y < (open + 1) * rowHeight + gap) return open;
    return Math.floor((y - gap) / rowHeight);
  };
  const first = Math.max(0, at(scrollTop) - overscan);
  const end = Math.min(total, at(scrollTop + Math.max(0, viewHeight)) + 1 + overscan);
  const full = total * rowHeight + gap;
  const from = Math.min(first, end);
  return { first: from, end, before: top(from), after: Math.max(0, full - top(end)) };
}

/** Run `fn` over `items` with at most `limit` calls in flight; results in input order. */
export async function mapLimit<T, R>(items: readonly T[], limit: number, fn: (item: T, i: number) => Promise<R>): Promise<R[]> {
  const out = new Array<R>(items.length);
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const i = next++;
      out[i] = await fn(items[i], i);
    }
  };
  await Promise.all(Array.from({ length: Math.max(1, Math.min(limit, items.length)) }, worker));
  return out;
}

/** Every shop id of the directory, in list order. */
export function shopIds(dir: ShopDirectory | null | undefined): number[] {
  const out: number[] = [];
  for (const s of Array.isArray(dir?.systems) ? dir.systems : []) for (const p of Array.isArray(s.locations) ? s.locations : []) for (const x of Array.isArray(p.shops) ? p.shops : []) out.push(x.id);
  return out;
}

/** "Ship weapons · Missiles & torpedoes +2": a shop's biggest categories for the list. */
export function topCategories(s: ShopSummary, max = 2): string {
  const c = Array.isArray(s.categories) ? [...s.categories].sort((a, b) => b.count - a.count) : [];
  const head = c.slice(0, max).map((x) => CATEGORY_LABEL[x.category]);
  return head.join(' · ') + (c.length > max ? ` +${c.length - max}` : '');
}
