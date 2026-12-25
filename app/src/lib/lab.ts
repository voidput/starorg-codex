/**
 * "Open in Lab": pages of StarOrg Lab (lab.starorg.tools) on one ship or ore. The webview names
 * the page and the record; Rust builds the address and opens it (`openLab` in links.ts,
 * contract/types.rs, `starorg_core::lab`). The Lab has LIVE and PTU data only.
 */
import type * as T from './contract/types.ts';

export const LAB_SHIP_PAGES: { id: T.LabShipPage; label: string }[] = [
  { id: 'time-to-kill', label: 'Time to kill' },
  { id: 'missiles', label: 'Missiles and countermeasures' },
  { id: 'fire-targets', label: 'Fire targets' },
];

/** Whether the Lab has data of this channel. */
export function labHas(channel: string | null | undefined): channel is string {
  return ['live', 'ptu'].includes((channel ?? '').toLowerCase());
}
