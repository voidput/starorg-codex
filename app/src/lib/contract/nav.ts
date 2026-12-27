/**
 * Navigation in contract form (app/src-tauri/src/contract/nav.rs): which regions and places of a
 * body are in light, and when that changes. Re-exported by types.ts. The words are in lib/daylight.ts.
 *
 * Three commands over the app's data, and five over the live guidance (app/src-tauri/src/navlive):
 * the destination and the player's position are kept in memory while the plugin is on, never saved
 * or sent. Only a correction of a body's turn is saved, in degrees.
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
  /** The spot in the body's own frame, metres. */
  loc: [number, number, number];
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

/** Where to go. */
export interface NavDest {
  body: string;
  name: string;
  loc: [number, number, number];
}

/** `fix`: read, and not moved since. `estimate`: moved on by Live telemetry. `poor`: ask for a new one. */
export type NavQuality = 'fix' | 'estimate' | 'poor';
export type NavStep = 'pick' | 'locate' | 'travel' | 'fly' | 'again' | 'arrived';
/** `waiting`: allowed, no game runs. `missing`: this desktop has no way to read it. */
export type NavClipboard = 'off' | 'waiting' | 'reading' | 'missing';

export interface NavYou {
  body: string;
  body_name: string;
  loc: [number, number, number];
  lat: number;
  lon: number;
  alt: number;
  /** When `/showlocation` was read. */
  fix_ms: number;
  quality: NavQuality;
}

export interface NavLiveWay {
  distance: number;
  bearing: number | null;
  /** Degrees to turn, right is positive; null without Live telemetry, as the time is. */
  turn: number | null;
  /** Seconds. */
  eta: number | null;
  /** The destination's height less yours, metres. */
  climb: number;
}

export interface NavNear {
  name: string;
  sort: string;
  distance: number;
  bearing: number;
}

export interface NavCorrection {
  body: string;
  body_name: string;
  degrees: number;
}

/** The live guidance at one moment. */
export interface NavLive {
  at_ms: number;
  clipboard: NavClipboard;
  step: NavStep;
  dest: NavDest | null;
  dest_body_name: string | null;
  /** The place guidance ended at by itself (within the stop distance); older samples lack it. */
  arrived?: string | null;
  you: NavYou | null;
  /** Why the position was dropped. */
  lost: 'jump' | 'respawn' | null;
  /** The last line read was not near a planet or moon of the data. */
  nowhere: boolean;
  way: NavLiveWay | null;
  heading: number | null;
  speed: number | null;
  near: NavNear[];
  corrections: NavCorrection[];
}

export interface NavCommandMap {
  nav_daylight: [{ req: NavDaylightRequest }, NavDaylight];
  nav_read: [{ req: { text: string; body: string } }, NavSpot];
  nav_way: [{ req: { body: string; from: [number, number, number]; to: [number, number, number] } }, NavWay];
  nav_live: [Record<string, never>, NavLive];
  nav_go: [{ req: { dest: NavDest | null } }, NavLive];
  nav_fix: [{ req: { text: string; body: string } }, NavLive];
  nav_here: [{ req: NavDest }, NavLive];
  nav_forget: [{ req: { correction: string | null } }, NavLive];
}

/** Same order as `NAV_COMMAND_NAMES` in contract/nav.rs. */
export const NAV_COMMANDS = ['nav_daylight', 'nav_read', 'nav_way', 'nav_live', 'nav_go', 'nav_fix', 'nav_here', 'nav_forget'] as const satisfies readonly (keyof NavCommandMap)[];

export const navApi = {
  daylight: (req: NavDaylightRequest) => call('nav_daylight', { req }),
  /** `text`: a place link or a `/showlocation` line; `body`: the one on show. */
  read: (text: string, body: string) => call('nav_read', { req: { text, body } }),
  way: (from: NavSpot, to: NavSpot) => call('nav_way', { req: { body: to.body, from: from.loc, to: to.loc } }),
  live: () => call('nav_live', {} as Record<string, never>),
  /** Guide to this spot; null ends it. */
  go: (dest: NavDest | null) => call('nav_go', { req: { dest } }),
  /** A pasted `/showlocation` line as the player's position. */
  fix: (text: string, body: string) => call('nav_fix', { req: { text, body } }),
  /** "I am here": the player's last reading was made at this spot. */
  here: (at: NavDest) => call('nav_here', { req: at }),
  forgetPosition: () => call('nav_forget', { req: { correction: null } }),
  forgetCorrection: (body: string) => call('nav_forget', { req: { correction: body } }),
};
