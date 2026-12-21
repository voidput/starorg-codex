/**
 * LAN view's address line for the developer card (docs/plans/specs/telemetry-lan-view.md):
 * the address in use and where it came from. Pure, so node can test it.
 */
import type { LanStatus } from './contract/lan';

/**
 * The line's label: "in use" only while listening. Otherwise the address is the one last tried
 * (or the typed one), and nothing listens on it.
 */
export function lanAddressLabel(s: Pick<LanStatus, 'state'>): string {
  return s.state === 'listening' ? 'Address in use' : 'Address';
}

/** `10.0.0.7, automatic`; without an address: what the app will do or did. */
export function lanAddressText(s: Pick<LanStatus, 'address' | 'address_source' | 'state'>): string {
  const from = s.address_source === 'manual' ? 'typed' : 'automatic';
  if (s.address) return `${s.address}, ${from}`;
  if (s.address_source === 'manual') return 'typed address';
  return s.state === 'no_address' ? 'automatic: none usable' : 'automatic (found when LAN view starts)';
}
