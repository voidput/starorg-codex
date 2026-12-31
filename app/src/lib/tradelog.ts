/**
 * Words, filters and sums for the Trade log (the plugin Trade log; components/screens/TradeLogScreen.svelte).
 * Rust matches the sells to the buys; the page only words and filters what it gets. Every number is a
 * request in the game log, so a result is always an "estimated trading result".
 */
import type { StatusTone } from './format';
import type { TradeLogLedger, TradeLogOldLogs, TradeLogRow, TradeLogSession, TradeLogSide, TradeLogStatus, TradeLogUnit } from './contract/tradelog';

export const TEXT = {
  off: 'What you bought and sold at commodity terminals shows here while it is on.',
  note: 'From the requests in your game log. The game does not log that a trade went through.',
  held: 'Bought and not seen sold. Lost cargo stays here too. When the newest purchase is more than 30 days old, the stock is no longer matched to sales.',
  others: 'Mined, salvaged or looted cargo, loose items, or bought before this list began or more than 30 days before the sale. Not in the result.',
  clear: 'Every trade of every channel is deleted from this PC for good. Older game logs do not bring back trades made before now.',
} as const;

const whole = (n: number): string => Math.round(Math.abs(n)).toLocaleString('en-US');

/** `12,500`; `signed`: `+12,500` / `−1,200`. The unit is in the column's heading or beside it. */
export function money(n: number, signed = false): string {
  const sign = Math.round(n) < 0 ? '−' : signed && Math.round(n) > 0 ? '+' : '';
  return `${sign}${whole(n)}`;
}

/** `32 SCU`, `0.5 SCU`, `7 items`. */
export function amount(quantity: number, unit: TradeLogUnit): string {
  if (unit === 'item') return `${quantity.toLocaleString('en-US')} ${quantity === 1 ? 'item' : 'items'}`;
  return `${(quantity / 100).toLocaleString('en-US', { maximumFractionDigits: 2 })} SCU`;
}

/** The price of one SCU, or of one item (`3,800 each`); null without an amount. */
export function unitPrice(total: number, quantity: number, unit: TradeLogUnit): string | null {
  if (quantity <= 0) return null;
  const price = unit === 'item' ? total / quantity : (total * 100) / quantity;
  const text = price.toLocaleString('en-US', { maximumFractionDigits: price < 100 ? 2 : 0 });
  return unit === 'item' ? `${text} each` : text;
}

/** A name of the log in readable form: `SCShop_Admin_lt_base_g` is `Admin lt base g`. */
export function logName(raw: string): string {
  return raw.replace(/^SCShop_/, '').replaceAll('_', ' ').trim() || raw;
}

/** Where a trade was made: the place when the log named one, else the shop; `full` has both as logged. */
export function whereOf(r: Pick<TradeLogRow, 'place' | 'shop'>): { text: string; full: string } {
  return { text: logName(r.place ?? r.shop), full: r.place ? `Place: ${r.place}. Shop: ${r.shop}.` : `Shop: ${r.shop}. The log names no place.` };
}

/** The server's reason in words: `InvalidQuantityError` is `Invalid quantity`. */
export function refusedText(reason: string): string {
  const words = reason
    .replace(/Error$/, '')
    .replaceAll('_', ' ')
    .replace(/([a-z\d])([A-Z])/g, '$1 $2')
    .trim()
    .toLowerCase();
  if (!words || words === 'unknown') return 'No reason in the log';
  return words[0]!.toUpperCase() + words.slice(1);
}

/** `12 Nov, 14:05`, with the year when it is another one than `now`'s. */
export function when(ms: number, now: number = Date.now()): string {
  const d = new Date(ms);
  const year = d.getFullYear() === new Date(now).getFullYear() ? undefined : 'numeric';
  return d.toLocaleString(undefined, { year, month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

/** {@link when} in two lines, for a narrow column: `12 Nov` (with the year when it is another one) and `14:05`. */
export function whenLines(ms: number, now: number = Date.now()): { date: string; time: string } {
  const d = new Date(ms);
  const year = d.getFullYear() === new Date(now).getFullYear() ? undefined : 'numeric';
  return { date: d.toLocaleDateString(undefined, { year, month: 'short', day: 'numeric' }), time: d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' }) };
}

/** {@link when} for the three column table: another year's date in figures (`14.11.26, 13:46`), as the long one does not fit. */
export function whenShort(ms: number, now: number = Date.now()): string {
  const d = new Date(ms);
  return d.getFullYear() === new Date(now).getFullYear() ? when(ms, now) : d.toLocaleString(undefined, { dateStyle: 'short', timeStyle: 'short' });
}

/** What the page filters by; null: all. */
export interface TradeFilter {
  /** A session's `run_ms`. */
  session: number | null;
  /** A record id. */
  commodity: string | null;
  side: TradeLogSide | null;
}

export const NO_FILTER: TradeFilter = { session: null, commodity: null, side: null };

export const rowsOf = (l: TradeLogLedger | null): TradeLogRow[] => (Array.isArray(l?.rows) ? l.rows : []);
export const sessionsOf = (l: TradeLogLedger | null): TradeLogSession[] => (Array.isArray(l?.sessions) ? l.sessions : []);

/** The commodities of the trades, by name. */
export function commoditiesOf(rows: readonly TradeLogRow[]): { id: string; name: string }[] {
  const names = new Map(rows.map((r) => [r.commodity, r.name]));
  return [...names].map(([id, name]) => ({ id, name })).sort((a, b) => a.name.localeCompare(b.name, 'en') || a.id.localeCompare(b.id));
}

/** The filter without what the list no longer has (another channel, a Clear). */
export function validFilter(f: TradeFilter, rows: readonly TradeLogRow[]): TradeFilter {
  return {
    session: rows.some((r) => r.run_ms === f.session) ? f.session : null,
    commodity: rows.some((r) => r.commodity === f.commodity) ? f.commodity : null,
    side: f.side,
  };
}

export function filterRows(rows: readonly TradeLogRow[], f: TradeFilter): TradeLogRow[] {
  return rows.filter((r) => (f.session === null || r.run_ms === f.session) && (f.commodity === null || r.commodity === f.commodity) && (f.side === null || r.side === f.side));
}

/** A sum of results; null when no sale of these trades was matched to a purchase ("0" would say it broke even). */
export function resultOf(rows: readonly TradeLogRow[], result: number, session: number | null = null): number | null {
  return rows.some((r) => (session === null || r.run_ms === session) && typeof r.result?.result === 'number') ? result : null;
}

/** What the reader does, as a badge. */
export function readerView(s: Pick<TradeLogStatus, 'reader' | 'channel'>): { tone: StatusTone; label: string; hint: string } {
  const log = s.channel ? `the ${s.channel} game log` : 'the game log';
  switch (s.reader) {
    case 'following':
      return { tone: 'success', label: s.channel ? `Reading ${s.channel}` : 'Reading', hint: `New trades in ${log} show up here by themselves.` };
    case 'catching-up':
      return { tone: 'info', label: 'Catching up', hint: `Reads ${log} from its start.` };
    case 'no-log':
      return { tone: 'muted', label: 'No game log yet', hint: `There is no Game.log${s.channel ? ` for ${s.channel}` : ''} yet. It starts with the game.` };
    case 'no-channel':
      return { tone: 'warning', label: 'No game channel', hint: 'No installed game channel was found.' };
    case 'starting':
      return { tone: 'muted', label: 'Starting', hint: 'The reader is starting.' };
    default:
      return { tone: 'warning', label: 'Not reading', hint: 'The reader stopped. Turn the plugin off and on in Settings.' };
  }
}

const logs = (n: number): string => `${n.toLocaleString('en-US')} older ${n === 1 ? 'log' : 'logs'}`;

/** What became of "Read older game logs"; null before the first press. */
export function oldLogsText(o: TradeLogOldLogs): string | null {
  const of = o.channel ? ` of ${o.channel}` : '';
  if (o.state === 'idle') return null;
  if (o.state === 'reading') return o.files ? `Reading ${logs(o.files)}${of}: ${(o.files_read + o.files_failed).toLocaleString('en-US')} done` : `Looking for older logs${of}`;
  if (!o.files) return `No unread older logs${of}.`;
  const failed = o.files_failed ? ` ${logs(o.files_failed)} could not be read. Press the button to try again.` : '';
  return `Read ${logs(o.files_read)}${of}.${failed}`;
}

/** {@link oldLogsText} for a screen reader: without the running count, which would be read out at every poll. */
export function oldLogsSpoken(o: TradeLogOldLogs): string {
  return (o.state === 'reading' && o.files ? `Reading ${logs(o.files)}${o.channel ? ` of ${o.channel}` : ''}` : oldLogsText(o)) ?? '';
}
