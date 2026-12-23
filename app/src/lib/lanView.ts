/**
 * LAN view's words for the "Pair a device" drawer, the LAN view card and the privacy lines
 * (docs/plans/specs/telemetry-lan-view.md). Pure, so node can test it.
 */
import type { LanDevice, LanPairEnded, LanStatus } from './contract/lan';
import type { StatusTone } from './format';

/**
 * Paired devices on the network can view the live data now: LAN view on and listening.
 * The privacy lines ("Nothing leaves this PC") change while this holds.
 */
export function lanSharing(s: Pick<LanStatus, 'available' | 'state'> | null | undefined): boolean {
  return !!s?.available && s.state === 'listening';
}

/** The pairing window's time left as `m:ss`; null once it is past (the window closes by itself). */
export function pairTimeLeft(expiresMs: number, nowMs: number): string | null {
  const left = Math.ceil((expiresMs - nowMs) / 1000);
  if (!(left > 0)) return null;
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
}

/**
 * What the pairing panel says in place of a QR code that no longer works: the window ran out
 * (the PC's `pair_ended`, or the panel's own countdown reached 0 first) or wrong codes closed it.
 */
export function pairEndedText(ended: LanPairEnded): string {
  return ended === 'locked'
    ? 'Closed after too many wrong codes. A device that still shows this code cannot pair with it.'
    : 'Code expired. A device that still shows it cannot pair with it.';
}

/** The pairing panel's state: the ended block ("Code expired", "Closed after ...") or none. */
export function pairEndedShown(status: Pick<LanStatus, 'pairing' | 'request' | 'pair_ended'> | null | undefined, ranOut: boolean): LanPairEnded | null {
  if (!status) return null;
  if (status.pairing) return ranOut ? 'expired' : null;
  return status.request ? null : (status.pair_ended ?? null);
}

/** "New code" waits while a device asks to pair (Accept or Decline first). */
export function newCodeBlocked(status: { request?: unknown } | null | undefined): boolean {
  return !!status?.request;
}

/** "No device paired yet", "1 paired device (1 connected)", "3 paired devices". */
export function pairedText(devices: readonly Pick<LanDevice, 'connected'>[] | null | undefined): string {
  const list = Array.isArray(devices) ? devices : [];
  if (!list.length) return 'No device paired yet';
  const on = list.filter((d) => d.connected).length;
  const head = `${list.length} paired device${list.length === 1 ? '' : 's'}`;
  return on ? `${head} (${on} connected)` : head;
}

/**
 * A paired device's state on the PC's list: `connected` (its page streams now), `never` (paired
 * on the PC, but no signed request from its page yet: pairing may not have finished on the
 * device, so it can be removed and paired again), or null (it has connected before).
 */
export function deviceState(d: Pick<LanDevice, 'connected' | 'last_seen_ms'>): 'connected' | 'never' | null {
  if (d.connected) return 'connected';
  return d.last_seen_ms == null ? 'never' : null;
}

/** Why there is no pairing to offer yet, for a LAN view that is on but not listening. */
export function lanStateText(s: Pick<LanStatus, 'state' | 'settings' | 'telemetry_on'>): string {
  switch (s.state) {
    case 'listening':
      return 'LAN view is listening.';
    case 'off':
      return 'LAN view is off.';
    case 'waiting_for_telemetry':
      return s.telemetry_on ? 'LAN view starts with the live data: start Live telemetry.' : 'LAN view starts once Live telemetry is on.';
    case 'no_address':
      return 'No usable address of this PC on your network was found.';
    case 'port_in_use':
      return `Port ${s.settings.port} is in use by another program.`;
    case 'address_gone':
      return 'The address LAN view used is no longer on this PC.';
    case 'failed':
      return 'LAN view could not start.';
  }
}

/**
 * LAN view as a short badge and one sentence, for the Live page's Telemetry settings drawer
 * (the badge's tone also colours the LAN view card's): "Off", "Listening at
 * 192.168.1.20:8766.", or why it does not listen. Waiting for Live telemetry is news, not a
 * problem; no address, a port in use or a failure is.
 */
export function lanStatusLine(s: Pick<LanStatus, 'state' | 'settings' | 'telemetry_on' | 'address'>): { tone: StatusTone; label: string; text: string } {
  if (!s.settings.enabled || s.state === 'off') return { tone: 'muted', label: 'Off', text: 'Nothing is served on your network.' };
  if (s.state === 'listening') return { tone: 'success', label: 'Listening', text: s.address ? `Listening at ${s.address}:${s.settings.port}.` : 'Listening.' };
  if (s.state === 'waiting_for_telemetry') return { tone: 'info', label: 'Waiting', text: lanStateText(s) };
  return { tone: 'warning', label: 'Not listening', text: lanStateText(s) };
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/** A time before `now` in words: "just now", "5 min ago", "3 h ago", "2 days ago", and from 30
 *  days on its date (UTC): "on 14 Nov 2023". */
export function agoText(ms: number, now: number): string {
  const d = Math.max(0, now - ms);
  if (d < MIN) return 'just now';
  if (d < HOUR) return `${Math.floor(d / MIN)} min ago`;
  if (d < DAY) return `${Math.floor(d / HOUR)} h ago`;
  const n = Math.floor(d / DAY);
  if (n >= 30) {
    const t = new Date(ms);
    return `on ${t.getUTCDate()} ${MONTHS[t.getUTCMonth()]} ${t.getUTCFullYear()}`;
  }
  return `${n} day${n === 1 ? '' : 's'} ago`;
}

/**
 * A device's line under its name: "Last seen 5 min ago", then when it was paired and how. A
 * device online now, or one that never connected, already says so beside its name ("Online"
 * badge, "never connected"), so its line is only "Paired 2 days ago by QR code".
 */
export function deviceLine(d: Pick<LanDevice, 'connected' | 'last_seen_ms' | 'added_ms' | 'paired_by'>, now: number): string {
  const how = d.paired_by === 'qr' ? 'by QR code' : d.paired_by === 'code' ? 'by code' : '';
  const paired = `${agoText(d.added_ms, now)}${how ? ` ${how}` : ''}`;
  if (deviceState(d) !== null) return `Paired ${paired}`;
  return `Last seen ${agoText(d.last_seen_ms ?? 0, now)} · paired ${paired}`;
}
