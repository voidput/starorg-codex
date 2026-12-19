// Wording and grouping for the Wikelo screen (components/screens/WikeloScreen.svelte).
import type { WikeloAmount, WikeloSummary } from '@/lib/contract/types';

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
