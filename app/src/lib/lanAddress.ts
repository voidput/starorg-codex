/**
 * LAN view's address line for the developer card (docs/plans/specs/telemetry-lan-view.md):
 * the address in use and where it came from. Pure, so node can test it.
 */
import type { LanStatus } from './contract/lan';

/** Who can reach a private address: shown under the address line. */
export const LAN_REACH =
  'Devices on the same network can reach it, including other users of a VPN or a shared network (dorm, hotel, office) that gives this PC this address.';

/**
 * The line's label: "in use" only while listening. Otherwise the address is the one last tried
 * (or the typed one), and nothing listens on it.
 */
export function lanAddressLabel(s: Pick<LanStatus, 'state'>): string {
  return s.state === 'listening' ? 'Address in use' : 'Address';
}

/**
 * `10.0.0.7 (private address), automatic`; without an address: what the app will do or did.
 * LAN view only ever uses a private (RFC 1918) address, so one that shows is always private.
 * That says nothing about who shares the network: on a VPN that gives this PC a 10.x address,
 * or a shared network, others there can reach it too (LAN_REACH).
 */
export function lanAddressText(s: Pick<LanStatus, 'address' | 'address_source' | 'state'>): string {
  const from = s.address_source === 'manual' ? 'typed' : 'automatic';
  if (s.address) return `${s.address} (private address), ${from}`;
  if (s.address_source === 'manual') return 'typed address';
  return s.state === 'no_address' ? 'automatic: none usable' : 'automatic (found when LAN view starts)';
}
