/**
 * Navigation in contract form (app/src-tauri/src/contract/nav.rs): which regions and places of a
 * body are in light, and when that changes. Re-exported by types.ts. The words are in lib/daylight.ts.
 *
 * Three commands, none writes anything. The player's position comes in only as text they paste, and
 * is not kept.
 */
import { call } from './client';

/** The body the page opens on. */
export const HOME_BODY = 'Nyx1';
export const REGIONS = 'regions';

export interface NavDaylightRequest {
  body: string;
  /** `regions`, `all` or a kind id. */
  what: string;
  /** Words the name, kind or surroundings must have; empty: no filter. */
  text: string;
}

export interface NavBody {
  id: string;
  name: string;
  system: string;
  places: number;
}

export interface NavKind {
  id: string;
  label: string;
  count: number;
}

/** One region or place, and its light at `at_ms` of the answer. */
export interface NavRow {
  name: string;
  /** The land of a region (`desert`), the kind of a place ("Cave"). */
  sort: string;
  /** The settlement and region around it; may be empty. */
  near: string;
  light: boolean;
  /** Local time, 0 to 24; 12 is the star at its highest. */
  local_hours: number;
  /** The next sunrise and sunset, milliseconds since 1970; both null where the light never changes. */
  rise_ms: number | null;
  set_ms: number | null;
  lat: number;
  lon: number;
}

export interface NavDaylight {
  body: string;
  what: string;
  at_ms: number;
  /** One day of the body, from sunrise to sunrise. */
  day_ms: number;
  bodies: NavBody[];
  /** What this body has, regions first. */
  kinds: NavKind[];
  rows: NavRow[];
  /** Matches, those left out of `rows` too. */
  total: number;
  /** The game build the places come from. */
  build: string;
}

/** A spot from a pasted or opened link, or where the player was. */
export interface NavSpot {
  /** From `/showlocation`: the player, at the moment it was read. */
  here: boolean;
  body: string;
  body_name: string;
  /** Metres, in the body's own frame. */
  loc: [number, number, number];
  /** Metres over the body's radius. */
  alt: number;
  at_ms: number;
  day_ms: number;
  /** The spot's name and light. */
  row: NavRow;
}

export interface NavWay {
  /** Along the ground, metres. */
  distance: number;
  /** Compass bearing to set off on; null at the place and over a pole. */
  bearing: number | null;
}

export interface NavCommandMap {
  nav_daylight: [{ req: NavDaylightRequest }, NavDaylight];
  nav_read: [{ req: { text: string; body: string } }, NavSpot];
  nav_way: [{ req: { body: string; from: [number, number, number]; to: [number, number, number] } }, NavWay];
}

/** Same order as `NAV_COMMAND_NAMES` in contract/nav.rs. */
export const NAV_COMMANDS = ['nav_daylight', 'nav_read', 'nav_way'] as const satisfies readonly (keyof NavCommandMap)[];

export const navApi = {
  daylight: (req: NavDaylightRequest) => call('nav_daylight', { req }),
  /** `text`: a place link or a `/showlocation` line; `body`: the one on show. */
  read: (text: string, body: string) => call('nav_read', { req: { text, body } }),
  way: (from: NavSpot, to: NavSpot) => call('nav_way', { req: { body: to.body, from: from.loc, to: to.loc } }),
};
