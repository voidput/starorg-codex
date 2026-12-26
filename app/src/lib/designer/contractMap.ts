/**
 * Where an open contract is, as links to StarOrg Lab's map (docs/plans/specs/mission-places.md):
 * for the Missions panel (`mapLinks`, with names) and a cockpit's `map` element (`mapKeys`, without:
 * a panel never shows a place or a title). A link carries the channel, the system and the place,
 * nothing about the player. The windows of the PC offer the element its host
 * (lib/stores/contractMap.svelte.ts); a paired device and a stream have none, so there it only says
 * where it works. Pure, node tests (tests/contractmap.test.ts).
 */
import type { ContractMap, MissionsView } from '../contract/telemetry.ts';
import type { LabTarget } from '../contract/types.ts';
import { labHas } from '../lab.ts';

export interface MapLink {
  /** The place's name; null for a whole system. */
  name: string | null;
  system: string;
  target: LabTarget;
}
/** The links of one contract: its places, else its system, else none. */
export function mapLinks(map: ContractMap | null | undefined): MapLink[] {
  const places = Array.isArray(map?.places) ? map.places : [];
  if (places.length) return places.map((p) => ({ name: p.name, system: p.system, target: { kind: 'place', system: p.system, record: p.record } }));
  return map?.system ? [{ name: null, system: map.system, target: { kind: 'system', system: map.system } }] : [];
}

export interface MapKey {
  label: string;
  /** For a screen reader: what a press does. */
  says: string;
  target: LabTarget;
}
export interface MapKeys {
  keys: MapKey[];
  /** Why there is no key. */
  note: string | null;
}
export const NO_MAP_HOST = 'On the PC';
export const NO_CONTRACT = 'No contract';
export const NO_PLACE = 'Place not known';
export const NO_LAB_DATA = 'LIVE and PTU only';
const none = (note: string): MapKeys => ({ keys: [], note });

/** The keys for the contract the game tracks. */
export function mapKeys(view: Pick<MissionsView, 'active'> | null | undefined, channel: string | null | undefined): MapKeys {
  const tracked = (Array.isArray(view?.active) ? view.active : []).find((m) => m.tracked === true);
  if (!tracked) return none(NO_CONTRACT);
  const links = mapLinks(tracked.map);
  if (!links.length) return none(NO_PLACE);
  if (!labHas(channel)) return none(NO_LAB_DATA);
  return {
    keys: links.map((l, i) => {
      if (!l.name) return { label: 'Open system map', says: 'Open system map: the system of the contract, in your browser', target: l.target };
      if (links.length === 1) return { label: 'Open on map', says: 'Open on map: the place of the contract, in your browser', target: l.target };
      return { label: `Place ${i + 1}`, says: `Place ${i + 1}: open this place of the contract on the map, in your browser`, target: l.target };
    }),
    note: null,
  };
}

export interface MapHost {
  /** Null until read. */
  readonly now: MapKeys | null;
  /** Read while a map key is on screen; returns the release. */
  hold(): () => void;
  open(t: LabTarget): void;
}
let host: MapHost | null = null;
export const offerMap = (h: MapHost): void => void (host = h);
export const mapHost = (): MapHost | null => host;
