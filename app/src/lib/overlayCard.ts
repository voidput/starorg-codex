/**
 * The stream overlay card's status badge (components/settings/OverlaySection.svelte), apart so
 * node can test it. Listening with no OBS page connected says it waits for one: Live
 * telemetry's stream runs for the overlay only while a page is open (and 10 s after the last
 * one closed).
 */
import type { Corner, Cosmetics, HideShow, OverlayPrivacy, OverlayState, OverlayStatus, OverlayTheme, OverlayWidgets, Stale } from './contract/overlay';
import type { StatusTone } from './format';
import { COSMETIC_RANGE, type NumericCosmetic } from './overlay/options.ts';

export const OVERLAY_STATE_TEXT: Record<OverlayState, [StatusTone, string]> = {
  off: ['muted', 'Off'],
  waiting_for_telemetry: ['info', 'Waiting for Live telemetry'],
  listening: ['success', 'Listening'],
  port_in_use: ['warning', 'Port in use'],
  failed: ['destructive', 'Failed'],
};

/** The badge's tone and words for a status. */
export function overlayBadge(s: Pick<OverlayStatus, 'state' | 'port' | 'no_channel' | 'streams'>): { tone: StatusTone; label: string } {
  const [tone, label] = OVERLAY_STATE_TEXT[s.state];
  if (s.state !== 'listening') return { tone, label };
  const on = `Listening on 127.0.0.1:${s.port}`;
  if (s.no_channel) return { tone: 'warning', label: `${on}, no game channel` };
  if (s.streams === 0) return { tone: 'info', label: `${on}, waiting for an OBS page` };
  return { tone, label: on };
}

/**
 * The overlay in a short badge and one sentence, for the Live page's Telemetry settings drawer:
 * the badge is the state ("Listening"), the sentence where and what is missing.
 */
export function overlayStatusLine(s: Pick<OverlayStatus, 'state' | 'port' | 'no_channel' | 'streams' | 'error'>): { tone: StatusTone; label: string; text: string } {
  const { tone } = overlayBadge(s);
  const label = OVERLAY_STATE_TEXT[s.state][1];
  switch (s.state) {
    case 'off':
      return { tone, label, text: 'Nothing is served.' };
    case 'waiting_for_telemetry':
      return { tone, label, text: 'It starts once Live telemetry is on.' };
    case 'port_in_use':
      return { tone, label, text: s.error ?? `Port ${s.port} is in use by another program.` };
    case 'failed':
      return { tone, label, text: s.error ?? 'The overlay could not start.' };
    case 'listening': {
      const at = `On 127.0.0.1:${s.port}`;
      if (s.no_channel) return { tone, label, text: `${at}; no game channel to show yet.` };
      if (s.streams === 0) return { tone, label, text: `${at}; no OBS page is open.` };
      return { tone, label, text: `${at}; ${s.streams} OBS ${s.streams === 1 ? 'page' : 'pages'} connected.` };
    }
  }
}

/**
 * A typed size, opacity or scale as the app will take it: a whole number inside the range the
 * app accepts (`COSMETIC_RANGE`, the same as `Cosmetics::valid` in Rust), or null when it is
 * not a number at all (the saved value stays). `clamped`: the typed number was outside the
 * range (or had decimals) and was brought inside, so the card can say so.
 */
export function cosmeticNumber(key: NumericCosmetic, raw: string): { value: number | null; clamped: boolean } {
  const t = raw.trim();
  if (!/^[+-]?(\d+\.?\d*|\.\d+)$/.test(t)) return { value: null, clamped: false };
  const n = Number(t);
  if (!Number.isFinite(n)) return { value: null, clamped: false };
  const [lo, hi] = COSMETIC_RANGE[key];
  const value = Math.min(hi, Math.max(lo, Math.round(n)));
  return { value, clamped: value !== n };
}

/** The editor's numeric fields: label, unit and the range the app accepts. */
export const NUMBER_FIELDS: { key: NumericCosmetic; label: string; unit: string }[] = [
  { key: 'w', label: 'Width', unit: 'px' },
  { key: 'h', label: 'Height', unit: 'px' },
  { key: 'bg', label: 'Plate opacity', unit: '%' },
  { key: 'scale', label: 'Scale', unit: '%' },
];

export const CORNER_OPTIONS: { id: Corner; label: string }[] = [
  { id: 'tl', label: 'Top left' },
  { id: 'top', label: 'Top' },
  { id: 'tr', label: 'Top right' },
  { id: 'left', label: 'Left' },
  { id: 'center', label: 'Centre' },
  { id: 'right', label: 'Right' },
  { id: 'bl', label: 'Bottom left' },
  { id: 'bottom', label: 'Bottom' },
  { id: 'br', label: 'Bottom right' },
];
export const THEME_OPTIONS: [OverlayTheme, string][] = [
  ['hud', 'HUD'],
  ['dark', 'Dark'],
  ['light', 'Light'],
];
export const STALE_OPTIONS: [Stale, string][] = [
  ['hide', 'Hide'],
  ['dim', 'Dim'],
];
export const HIDE_SHOW_OPTIONS: [HideShow, string][] = [
  ['hide', 'Hide'],
  ['show', 'Show'],
];

/** "On foot" applies only where the whole ship bar is drawn (the parts placed alone draw nothing on foot). */
export const footApplies = (w: OverlayWidgets) => w.bar;
/** "No contract" applies only to an overlay with the mission tracker. */
export const emptyApplies = (w: OverlayWidgets) => w.mission;

/**
 * The privacy switches the card offers. `own_handle` is left out: nothing serves a handle to
 * the overlay today (docs/plans/specs/obs-overlay.md, decision 21), so a switch for it would
 * do nothing. Its saved value is kept as it is.
 */
export const PRIVACY_SWITCHES: { key: keyof OverlayPrivacy; label: string; hint: string }[] = [
  { key: 'earnings', label: 'Earnings', hint: 'Earned and net this session (never your balance).' },
  { key: 'mission_rewards', label: 'Mission rewards', hint: 'The number of blueprints the tracked contract rewards. The aUEC reward is not shown yet.' },
  {
    key: 'location',
    label: 'Location',
    hint: 'Where you are, the quantum destination, and mission titles and objectives in full. Off: the mission tracker shows only "Contract" and its progress (the app cannot yet hide just the place names). A contract another player made reads "Player contract" either way, unless Other players\' names is on.',
  },
  { key: 'ship_name', label: 'Ship name', hint: 'The name you gave your ship (the class shows either way).' },
  { key: 'crime_stat', label: 'CrimeStat', hint: 'Your CrimeStat level and its alerts.' },
  { key: 'other_names', label: "Other players' names", hint: 'Titles and objectives of contracts other players made.' },
  { key: 'shard', label: 'Shard', hint: 'The server shard you are on.' },
];

/**
 * The OBS URL as the app builds it (`views::url` in Rust): the short one, or every cosmetic key
 * the overlay uses written out (`accent` only with a ship widget, `foot` only with the bar,
 * `empty` only with the mission tracker). The in-browser mock uses it; a test compares it with
 * the Rust samples.
 */
export function overlayUrl(port: number, id: string, widgets: OverlayWidgets, c: Cosmetics, withOptions: boolean): string {
  const base = `http://127.0.0.1:${port}/o/${id}`;
  if (!withOptions) return base;
  const q = [`v=1`, `w=${c.w}`, `h=${c.h}`, `corner=${c.corner}`, `theme=${c.theme}`, `bg=${c.bg}`, `scale=${c.scale}`, `stale=${c.stale}`, `style=${c.style}`, `anim=${c.anim}`];
  if (widgets.bar || widgets.shields || widgets.hull_fuel || widgets.speed) q.push(`accent=${c.accent}`);
  if (widgets.bar) q.push(`foot=${c.foot}`);
  if (widgets.mission) q.push(`empty=${c.empty}`);
  return `${base}?${q.join('&')}`;
}

/** Every value inside the range the app accepts (`Cosmetics::valid`). */
export function cosmeticsValid(c: Pick<Cosmetics, NumericCosmetic>): boolean {
  return (Object.keys(COSMETIC_RANGE) as NumericCosmetic[]).every((k) => Number.isInteger(c[k]) && c[k] >= COSMETIC_RANGE[k][0] && c[k] <= COSMETIC_RANGE[k][1]);
}

/**
 * Answers in the order their requests were made: `next()` numbers a request (a change or a
 * poll), `accept(n)` says whether its answer may be applied, so an older answer (a poll that
 * left before a change, a slow change) never overwrites a newer one. The overlay store uses it.
 */
export class AnswerOrder {
  private made = 0;
  private applied = 0;
  next(): number {
    return ++this.made;
  }
  accept(n: number): boolean {
    if (n <= this.applied) return false;
    this.applied = n;
    return true;
  }
}

/**
 * The editor's numbers on their way to the app, per overlay and field. A typed value is sent
 * when it differs from the last value sent and not yet answered (else from the saved one), so
 * typing the old value back before the answer still saves it. Settled when its answer comes;
 * cleared on Reset.
 */
export class PendingNumbers {
  private sent = new Map<string, number>();
  shouldSend(id: string, key: NumericCosmetic, value: number, saved: number): boolean {
    const k = `${id}\u0000${key}`;
    return value !== (this.sent.has(k) ? this.sent.get(k) : saved);
  }
  send(id: string, key: NumericCosmetic, value: number): void {
    this.sent.set(`${id}\u0000${key}`, value);
  }
  /** The answer to `value` came (saved or refused): forget it unless a newer one was sent. */
  settled(id: string, key: NumericCosmetic, value: number): void {
    const k = `${id}\u0000${key}`;
    if (this.sent.get(k) === value) this.sent.delete(k);
  }
  clear(id: string): void {
    for (const k of [...this.sent.keys()]) if (k.startsWith(`${id}\u0000`)) this.sent.delete(k);
  }
}

/** OBS's WebSocket port as typed on Add to OBS: a whole number 1-65535, else null (nothing is sent). */
export function obsPortValue(raw: string): number | null {
  const t = raw.trim();
  if (!/^\d{1,5}$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 65535 ? n : null;
}

/**
 * The name Add to OBS gives an overlay's new Browser Source (`obs::source_name`): "StarOrg
 * Codex: <name>", control characters dropped, white space folded, the name cut to 64
 * characters; the id when nothing is left.
 */
export function obsSourceName(id: string, name: string): string {
  // eslint-disable-next-line no-control-regex
  const clean = (s: string) => [...s.split(/[\s\u0000-\u001f\u007f-\u009f]+/).filter(Boolean).join(' ')].slice(0, 64).join('').trimEnd();
  return `StarOrg Codex: ${clean(name) || clean(id)}`;
}
