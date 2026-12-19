/**
 * The commodity detail's layout as pure functions: the fact tiles on top, which sections show
 * (an empty one is hidden and named once in a quiet note), kiosk place text, the price age and
 * plain tier words. The detail component only renders what these return.
 */
import type { CommodityDetail, KioskPrice } from './contract/types';
import { numText } from './commodities.ts';
import { uexAgeDays } from './shops.ts';

/** Ids of the detail's sections; a fact tile jumps to one. */
export type SectionId = 'prices' | 'calc' | 'quality' | 'mined' | 'forms' | 'volatility' | 'cargo';

export interface FactTile {
  key: string;
  /** Small caps label ("Sells for"). */
  label: string;
  /** The big value ("10,900"). */
  value: string;
  /** Unit beside the value ("aUEC/SCU"). */
  unit?: string;
  /** One line under the value. */
  sub: string;
  tone?: 'good' | 'warn' | 'none' | 'link';
  /** The section it jumps to. */
  target: SectionId;
  /** A commodity id: the tile opens that commodity instead of jumping. */
  pick?: string;
}

/** Kiosk prices older than this many days are flagged in the warning tone. */
export const STALE_DAYS = 14;

const int = (v: number): string => Math.round(v).toLocaleString('en-US');

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** "21 Nov", with the year when it is not this year's (UTC), as `fmtShortDate` in format.ts. */
function shortDate(iso: string, now: Date): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const year = d.getUTCFullYear() === now.getUTCFullYear() ? '' : ` ${d.getUTCFullYear()}`;
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}${year}`;
}

/** "Hand-mined" for the FPS tier, "Vehicle-mined" for ground vehicles; other tiers as they are. */
export function tierText(t: string | null | undefined): string | null {
  if (!t) return null;
  if (/^fps/i.test(t)) return 'Hand-mined';
  if (/groundvehicle|roc/i.test(t)) return 'Vehicle-mined';
  return t;
}

/** A kiosk's place without its system, and the system: "Ruin Station, Terminus" and "Pyro". */
export function kioskPlace(k: Pick<KioskPrice, 'location' | 'system'>): { place: string; system: string | null } {
  const parts = k.location.split(', ').filter(Boolean);
  const last = parts.at(-1) ?? null;
  const system = k.system ?? (parts.length > 1 ? last : null);
  if (system && last && last.toLowerCase() === system.toLowerCase() && parts.length > 1) parts.pop();
  return { place: parts.join(', ') || k.location, system };
}

/** "Guns Ruin · Pyro": a kiosk in one short line. */
export function kioskShort(k: Pick<KioskPrice, 'terminal' | 'location' | 'system'>): string {
  const { system } = kioskPlace(k);
  return system ? `${k.terminal} · ${system}` : k.terminal;
}

/** "Guns Ruin · Pyro · 10,900 aUEC/SCU" for the calculator's kiosk pickers ("(old)" when stale). */
export function kioskOption(k: Pick<KioskPrice, 'terminal' | 'location' | 'system' | 'price' | 'stale'>): string {
  return `${kioskShort(k)} · ${int(k.price)} aUEC/SCU${k.stale ? ' (old)' : ''}`;
}

/** How old the kiosk prices are: "21 Nov", the days, and whether that is old. Null without a date. */
export function priceAge(fetched: string | null | undefined, now: Date = new Date()): { date: string; days: number; stale: boolean } | null {
  const days = uexAgeDays(fetched, now);
  if (days === null || !fetched) return null;
  return { date: shortDate(fetched, now), days, stale: days > STALE_DAYS };
}

/** "21 Nov (27 days old)" when old, else "21 Nov"; "today" for a fetch today. */
export function priceAgeText(fetched: string | null | undefined, now: Date = new Date()): string | null {
  const a = priceAge(fetched, now);
  if (!a) return null;
  if (a.days === 0) return 'today';
  return a.stale ? `${a.date} (${a.days} days old)` : a.date;
}

/** Mining places (belts and spots) and the systems they are in. */
export function minedSummary(c: Pick<CommodityDetail, 'mined'>): { places: number; systems: string[] } {
  if (!Array.isArray(c.mined)) return { places: 0, systems: [] };
  let places = 0;
  const systems: string[] = [];
  const add = (s: string | null | undefined) => {
    if (s && !systems.includes(s)) systems.push(s);
  };
  for (const m of c.mined) {
    places += m.belts.length + m.spots.length;
    for (const b of m.belts) add(b.system);
    for (const s of m.spots) add(s.place ? (s.place.split(', ').at(-1) ?? null) : null);
  }
  return { places, systems };
}

/** A resource with a quality curve or a mining place: it opens on the Mining page too. */
export const isMineable = (c: Pick<CommodityDetail, 'quality' | 'mined'>): boolean => !!c.quality || (Array.isArray(c.mined) && c.mined.length > 0);

/**
 * The fact tiles, at most six: prices (when the kiosk prices are there), quality, volatility,
 * mining places, the refined or raw form, and the cargo unit when there is room. Fewer than
 * two say nothing the sections below do not, so then there are none.
 */
export function factTiles(c: CommodityDetail): FactTile[] {
  const t: FactTile[] = [];
  const m = c.market;
  if (m.loaded) {
    const s = m.sell[0];
    const b = m.buy[0];
    if (s) t.push({ key: 'sell', label: 'Sells for', value: int(s.price), unit: 'aUEC/SCU', sub: `best: ${kioskShort(s)}`, tone: 'good', target: 'prices' });
    else if (b) t.push({ key: 'sell', label: 'Sells for', value: 'No buyer', sub: 'no kiosk buys it in UEX', tone: 'none', target: 'prices' });
    if (b) t.push({ key: 'buy', label: 'Buy for', value: int(b.price), unit: 'aUEC/SCU', sub: `cheapest: ${kioskShort(b)}`, target: 'prices' });
    else if (s) t.push({ key: 'buy', label: 'Buy for', value: 'Not sold', sub: 'no kiosk sells it in UEX', tone: 'none', target: 'prices' });
    if (s && b) {
      const d = s.price - b.price;
      const pct = b.price > 0 ? `${((d / b.price) * 100).toFixed(1)}%` : '–';
      t.push({ key: 'profit', label: 'Profit per SCU', value: `${d >= 0 ? '+' : '−'}${int(Math.abs(d))}`, unit: 'aUEC', sub: `${pct} · best sell, cheapest buy`, tone: d >= 0 ? 'good' : 'warn', target: 'calc' });
    }
  }
  if (c.quality) {
    const r = c.quality.range;
    const span = r.min !== null && r.max !== null ? `rolls ${int(Math.max(r.min, 0))}–${int(r.max)}` : 'roll range not known';
    t.push({ key: 'quality', label: 'Quality', value: tierText(c.quality.tier) ?? 'Rolls', sub: span, target: 'quality' });
  }
  if (c.volatility) {
    const boom = c.damage.find((d) => d.explosion_damage !== null && d.explosion_damage > 0);
    const v = c.volatility;
    const sub =
      v.decay_per_second !== null
        ? `loses ${numText(v.decay_per_second)} health/s`
        : boom
          ? `${int(boom.explosion_damage!)} damage when it blows`
          : v.volatility !== null
            ? `factor ${numText(v.volatility)}`
            : 'handle with care';
    t.push({ key: 'volatile', label: 'Volatile cargo', value: boom ? 'Explodes' : 'Unstable', sub, tone: 'warn', target: 'volatility' });
  }
  const mined = minedSummary(c);
  if (mined.places > 0) {
    t.push({
      key: 'mined',
      label: 'Mined at',
      value: `${mined.places} place${mined.places === 1 ? '' : 's'}`,
      sub: mined.systems.length ? mined.systems.join(', ') : 'caves and event rocks',
      target: 'mined',
    });
  }
  if (c.refined) t.push({ key: 'form', label: 'Refines into', value: c.refined.name, sub: 'at a refinery', tone: 'link', target: 'forms', pick: c.refined.id });
  else if (c.raw_sources[0]) {
    const r = c.raw_sources[0];
    t.push({ key: 'form', label: 'Refined from', value: r.name, sub: c.mined === null ? 'mine the raw form' : 'its raw form', tone: 'link', target: 'forms', pick: r.id });
  }
  const unit = c.cargo.find((i) => i.capacity_scu !== null);
  if (unit && t.length < 5) t.push({ key: 'cargo', label: 'Cargo unit', value: numText(unit.capacity_scu, 3), unit: 'SCU', sub: unit.kind ?? 'cargo box', target: 'cargo' });
  return t.length < 2 ? [] : t.slice(0, 6);
}

export interface DetailPlan {
  /** `table`: kiosk rows; `missing`: the prices were not downloaded (a callout); `hidden`: no kiosk lists it. */
  prices: 'table' | 'missing' | 'hidden';
  quality: boolean;
  /** `table`: places; `none`: hidden (said in the note or, for a refined form, in Forms). */
  mined: 'table' | 'none';
  forms: boolean;
  volatility: boolean;
  cargo: boolean;
  /** A refined form that is not mined itself: Forms says where its raw form is mined. */
  refinedOnly: boolean;
  /** Plain names of the hidden sections, for the one quiet note. */
  hidden: string[];
  /** Nothing at all is known: one message in place of every section. */
  nothing: boolean;
}

/** Which sections show; the hidden ones in plain words. */
export function detailPlan(c: CommodityDetail): DetailPlan {
  const hidden: string[] = [];
  const m = c.market;
  const prices: DetailPlan['prices'] = !m.loaded ? 'missing' : m.buy.length || m.sell.length ? 'table' : 'hidden';
  if (prices === 'hidden') hidden.push('kiosk prices (no kiosk lists it in UEX)');
  const quality = !!c.quality;
  if (!quality) hidden.push('quality curve');
  const refinedOnly = c.mined === null && c.raw_sources.length > 0;
  const mined: DetailPlan['mined'] = Array.isArray(c.mined) && c.mined.length ? 'table' : 'none';
  if (mined === 'none' && !refinedOnly) hidden.push(c.mined === null ? 'mining places (mining data not read)' : 'mining place');
  const forms = !!c.refined || c.raw_sources.length > 0;
  if (!forms) hidden.push('refined or raw form');
  const volatility = !!c.volatility;
  if (!volatility) hidden.push('volatility');
  const cargo = c.cargo.length > 0;
  if (!cargo) hidden.push('cargo item');
  const nothing = prices === 'hidden' && !quality && mined === 'none' && !forms && !volatility && !cargo;
  return { prices, quality, mined, forms, volatility, cargo, refinedOnly, hidden, nothing };
}
