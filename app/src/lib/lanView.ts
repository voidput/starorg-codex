/**
 * LAN view's words for the "Pair a device" drawer, the developer card and the privacy lines
 * (docs/plans/specs/telemetry-lan-view.md). Pure, so node can test it.
 */
import type { LanDevice, LanStatus } from './contract/lan';

/**
 * Paired devices on the network can view the live data now: a build with LAN view, listening.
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

/** "No device paired yet", "1 paired device (1 connected)", "3 paired devices". */
export function pairedText(devices: readonly Pick<LanDevice, 'connected'>[] | null | undefined): string {
  const list = Array.isArray(devices) ? devices : [];
  if (!list.length) return 'No device paired yet';
  const on = list.filter((d) => d.connected).length;
  const head = `${list.length} paired device${list.length === 1 ? '' : 's'}`;
  return on ? `${head} (${on} connected)` : head;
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
