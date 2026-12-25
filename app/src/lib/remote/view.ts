/**
 * What the paired page (LAN view; docs/plans/specs/telemetry-lan-view.md) shows differently
 * from the display window. Pure helpers, unit-tested in tests/lanremote.test.ts.
 */
import type { TelemetryAlert } from '../contract/telemetry';
import type { StatusHero } from '../telemetry';

/** Waits before each new try of the event stream after a drop (the last one repeats). */
export const RECONNECT_MS = [1000, 2000, 5000, 10_000] as const;

/** The wait before try `attempt` (0: the first after a drop). */
export function reconnectDelay(attempt: number): number {
  return RECONNECT_MS[Math.min(Math.max(0, attempt), RECONNECT_MS.length - 1)]!;
}

/** Stopped on a device, with no reason from the PC (yet): it is starting by itself. */
export const STOPPED_ON_DEVICE = 'Not reading the game yet. The PC starts it by itself while this page is open; if it stays stopped, open Live telemetry on the PC.';

/** Why the PC does not stream for this device (`lan_note` in its `telemetry_status`;
 *  `LAN_NOTE_*` in app/src-tauri/src/contract/telemetry.rs). No setup step or file name of the
 *  PC's here: the page only points to where to look on the PC. The page reads the status
 *  again every few seconds while its stream is up (transport.ts `STATUS_POLL_MS`), so a note
 *  the PC sets after the page connected still shows. */
export const LAN_NOTES: Record<string, string> = {
  no_line: 'The game on the PC is not set up for live telemetry yet. Finish the setup on the PC in Settings > Add-ons > Live telemetry, then start the game.',
  start_failed: 'The PC could not start reading the game. Open Live telemetry on the PC to see why.',
};

/** The PC's `lan_note` from a served status (a field only the paired page gets). */
export function lanNoteOf(status: unknown): string | null {
  const n = (status as { lan_note?: unknown } | null)?.lan_note;
  return typeof n === 'string' ? n : null;
}

/**
 * The cockpit's standby on a paired device: no Start or Open Settings button and none of the
 * PC's setup steps (a device has no Start, Stop or setup control; the PC starts reading the
 * game by itself while this page is open, with Live telemetry on there); the action is named
 * as a step to take on the PC instead, and so is typing a refused passphrase.
 */
export function remoteHero(hero: StatusHero | null, note: string | null = null): StatusHero | null {
  if (!hero) return hero;
  // The passphrase field is on the PC only (passphraseHelp's "type it below").
  const detail = hero.detail.replace('type it below', 'type it on the PC');
  if (!hero.action && hero.steps.length === 0) return detail === hero.detail ? hero : { ...hero, detail };
  // Stopped: the PC starts reading the game by itself while this page is open (LAN view holds
  // the stream like the telemetry bridge); when it cannot, it says why (`lan_note`).
  if (hero.action === 'start' && hero.title === 'Stopped') return { ...hero, action: null, steps: [], detail: LAN_NOTES[note ?? ''] ?? STOPPED_ON_DEVICE };
  const onPc = hero.action === 'start' ? 'Start it on the PC.' : hero.action === 'settings' ? 'Change it in Settings on the PC.' : '';
  return { ...hero, action: null, steps: [], detail: [detail, onPc].filter(Boolean).join(' ') };
}

/**
 * Why pairing failed, as the PC said it (`reason` in a refusal's body, see
 * app/src-tauri/src/lan/pairing.rs `Refusal`) or as the page saw it.
 * - `network`: the request never got an answer (a `TypeError` from fetch).
 * - `browser`: something this browser lacks or refused (any other exception).
 * - `status`: an answer the page does not know (`status` set).
 */
export type PairReason =
  | 'expired'
  | 'no_window'
  | 'bad_code'
  | 'busy'
  | 'declined'
  | 'locked'
  | 'rate_limited'
  | 'bad_request'
  | 'not_allowed_origin'
  | 'network'
  | 'browser'
  | 'status';

/** A failed pairing step: the reason and what the page may show with it (never a code). */
export class PairFailure extends Error {
  reason: PairReason;
  /** `rate_limited`: seconds to wait. */
  retryAfter: number | null;
  /** `status`: the HTTP status. */
  status: number | null;
  /** `network` and `browser`: the exception's name (e.g. `TypeError`). */
  errorName: string | null;
  constructor(reason: PairReason, o: { retryAfter?: number | null; status?: number | null; errorName?: string | null } = {}) {
    super(reason);
    this.name = 'PairFailure';
    this.reason = reason;
    this.retryAfter = o.retryAfter ?? null;
    this.status = o.status ?? null;
    this.errorName = o.errorName ?? null;
  }
}

const KNOWN: readonly PairReason[] = ['expired', 'no_window', 'bad_code', 'busy', 'declined', 'locked', 'rate_limited', 'bad_request', 'not_allowed_origin'];

/** The failure a refused answer stands for (its body's `reason`, else by status). */
export async function pairRefusal(r: Response): Promise<PairFailure> {
  let v: { reason?: unknown; retry_after?: unknown } = {};
  try {
    v = (await r.json()) as typeof v;
  } catch {
    /* not JSON: by status below */
  }
  const reason = typeof v.reason === 'string' && (KNOWN as readonly string[]).includes(v.reason) ? (v.reason as PairReason) : null;
  const header = Number(r.headers.get('Retry-After'));
  const retryAfter = typeof v.retry_after === 'number' ? v.retry_after : Number.isFinite(header) && header > 0 ? header : null;
  if (reason) return new PairFailure(reason, { retryAfter, status: r.status });
  if (r.status === 409) return new PairFailure('busy', { status: r.status });
  if (r.status === 429) return new PairFailure('rate_limited', { retryAfter, status: r.status });
  if (r.status === 400 || r.status === 411 || r.status === 413 || r.status === 415) return new PairFailure('bad_request', { status: r.status });
  return new PairFailure('status', { status: r.status });
}

/** Any error a pairing step threw, as a failure (an exception keeps only its kind and name;
 *  the sentence shows the kind only). */
export function pairFailureOf(err: unknown): PairFailure {
  if (err instanceof PairFailure) return err;
  const name = err instanceof Error ? err.name || 'Error' : typeof err;
  // fetch rejects with a TypeError when there is no answer (network, PC gone, blocked).
  return new PairFailure(name === 'TypeError' ? 'network' : 'browser', { errorName: name });
}

/** The sentence the pairing screen shows for a failure; `via` is how this page has the code.
 *  Each one says what to do next, on the PC ("New code", "Pair a device") or here. */
export function pairFailText(f: PairFailure, via: 'qr' | 'code'): string {
  switch (f.reason) {
    case 'expired':
      return via === 'qr'
        ? 'This QR code has run out or was replaced by a new one. Press New code on the PC and scan the new QR code.'
        : 'This code has run out or was replaced by a new one. Press New code on the PC, then type the code it shows.';
    case 'no_window':
      return 'No pairing code is open on the PC now (it was closed, it closed after wrong codes, or the app restarted). Press Pair a device on the PC, then scan or type the new code.';
    case 'bad_code':
      return via === 'qr'
        ? 'This link does not match the code the PC shows now. Scan the QR code on the PC again.'
        : 'That code does not match the one the PC shows. Check it and type it again.';
    case 'busy':
      return 'Another device is pairing now. Wait until the PC has answered it, then try again.';
    case 'declined':
      return 'The PC declined this device. To try again, press Pair a device on the PC and scan or type the new code.';
    case 'locked':
      return 'Too many wrong codes: the PC closed the pairing window. Press New code on the PC, then scan or type the new code.';
    case 'rate_limited':
      return f.retryAfter ? `Too many tries from this device. Wait ${f.retryAfter} s, then try again.` : 'Too many tries from this device. Wait a minute, then try again.';
    case 'bad_request':
      return via === 'qr'
        ? 'The PC did not accept this request. Use plain letters and digits in the device name, then scan the QR code on the PC again.'
        : 'The PC did not accept this request. Use plain letters and digits in the device name, then type the code again.';
    case 'not_allowed_origin':
      return "The PC refused this page's address. Open the link the PC shows exactly as it is, with its numbers and port.";
    case 'network':
      return 'Could not reach the PC. Check that this device is on the same network as the PC and LAN view is on there, then try again.';
    case 'browser':
      return 'This browser could not pair. Try an up-to-date Chrome, Safari or Firefox.';
    default:
      return `Pairing did not work (the PC answered ${f.status ?? '?'}). Press New code on the PC and try again.`;
  }
}

/** Device names: at most this many characters (as `NAME_MAX` in app/src-tauri/src/lan/devices.rs). */
export const NAME_MAX = 32;

/** Format and separator characters the PC drops from a name (`is_format_or_separator` in
 *  app/src-tauri/src/lan/devices.rs): emoji joiners and variation selectors among them. */
function formatOrSeparator(c: number): boolean {
  const r = (a: number, b: number) => c >= a && c <= b;
  return (
    [0x00ad, 0x034f, 0x061c, 0x115f, 0x1160, 0x17b4, 0x17b5, 0x180e, 0x3164, 0xfeff, 0xffa0, 0x06dd, 0x070f, 0x08e2, 0x110bd, 0x110cd].includes(c) ||
    r(0x0600, 0x0605) ||
    r(0x0890, 0x0891) ||
    r(0x180b, 0x180f) ||
    r(0x200b, 0x200f) ||
    r(0x2028, 0x202e) ||
    r(0x2060, 0x206f) ||
    r(0xfe00, 0xfe0f) ||
    r(0xfff0, 0xfffb) ||
    r(0x13430, 0x1343f) ||
    r(0x1bca0, 0x1bca3) ||
    r(0x1d173, 0x1d17a) ||
    r(0xe0000, 0xe0fff)
  );
}

/**
 * The device name as the PC stores it (`clean_name` in app/src-tauri/src/lan/devices.rs):
 * control, format and separator characters dropped, every space a plain one, at most
 * [`NAME_MAX`] characters (whole characters, never half an emoji), trimmed. The page sends
 * this, so a name with an emoji is not refused as a malformed request.
 */
export function cleanDeviceName(raw: string): string {
  const out: string[] = [];
  for (const ch of raw) {
    if (out.length >= NAME_MAX) break;
    const c = ch.codePointAt(0)!;
    if (/\p{Cc}/u.test(ch) || formatOrSeparator(c)) continue;
    // A lone surrogate is no character the PC can read.
    if (c >= 0xd800 && c <= 0xdfff) continue;
    out.push(/\s/u.test(ch) ? ' ' : ch);
  }
  return out.join('').trim();
}

/** The full screen button of the paired page's bar (RemoteBar.svelte). */
export interface FullscreenButton {
  show: boolean;
  label: string;
  pressed: boolean;
}

/**
 * The bar's full screen button: shown only where this browser can go full screen
 * (`document.fullscreenEnabled` true; iPhone Safari has no Fullscreen API, so none there), its
 * words and `aria-pressed` by whether the page is full screen now (`fullscreenchange`).
 */
export function fullscreenButton(enabled: unknown, active: boolean): FullscreenButton {
  if (enabled !== true) return { show: false, label: 'Full screen', pressed: false };
  return active ? { show: true, label: 'Exit full screen', pressed: true } : { show: true, label: 'Full screen', pressed: false };
}

/** The short note when the browser refused full screen (a failed request is never thrown on). */
export const FULLSCREEN_REFUSED = 'Full screen did not open here.';
/** The note when leaving full screen failed (the page stays full screen). */
export const FULLSCREEN_EXIT_FAILED = 'Full screen did not close here.';
/** The note for a failed tap: by whether it was leaving full screen or entering it. */
export const fullscreenFailText = (exiting: boolean): string => (exiting ? FULLSCREEN_EXIT_FAILED : FULLSCREEN_REFUSED);

/** How long an alert banner stays (the PC's toast times). */
export const BANNER_MS = { info: 5000, warn: 8000, critical: 12_000 } as const;
/** Banners shown at once (the newest). */
export const BANNERS_MAX = 3;

/** One alert as the paired page shows it: a banner, visual only. */
export interface AlertBanner {
  rule: string;
  severity: TelemetryAlert['severity'];
  text: string;
  /** Unix ms when it goes. */
  until: number;
}

/**
 * The banners after `fired` came with an event at `now`: a newer alert of a rule replaces its
 * banner, a sound-only one (a Game.log event's sound) shows none, gone ones drop, newest first,
 * at most [`BANNERS_MAX`].
 */
export function takeBanners(shown: readonly AlertBanner[], fired: readonly TelemetryAlert[], now: number): AlertBanner[] {
  const fresh = fired.filter((a) => !a.sound_only).map((a) => ({ rule: a.rule, severity: a.severity, text: a.text, until: now + BANNER_MS[a.severity] }));
  const rules = new Set(fresh.map((b) => b.rule));
  const kept = shown.filter((b) => b.until > now && !rules.has(b.rule));
  return [...fresh.reverse(), ...kept].slice(0, BANNERS_MAX);
}
