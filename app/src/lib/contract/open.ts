/**
 * Open links: types mirrored from app/src-tauri/src/contract/open.rs plus the client call.
 * Re-exported by types.ts.
 *
 * A `starorg-codex://open/<screen>?q=<text>` link (from the local MCP server or a voice
 * assistant) opens the app on a screen with its search filled in. The backend checks the
 * link strictly (src-tauri/src/openlink.rs), brings the window forward, emits
 * `OPEN_LINK_EVENT` with the link and holds it for a cold start (`open_pending_link`). It only
 * navigates: nothing is applied, launched, written or turned on.
 */
import { call } from './client';

/** Event name of "an open link arrived"; the payload is the `OpenLink`. */
export const OPEN_LINK_EVENT = 'open-link';

/** The screens an open link can name (`missions` is Missions & stats). */
export type OpenScreen = 'blueprints' | 'mining' | 'commodities' | 'loot' | 'wikelo' | 'shops' | 'missions' | 'navigation';

/** Every `OpenScreen`, in the Rust enum's order (a Rust test compares them). */
export const OPEN_SCREENS = ['blueprints', 'mining', 'commodities', 'loot', 'wikelo', 'shops', 'missions', 'navigation'] as const satisfies readonly OpenScreen[];

/** A checked open link: the screen and its search (trimmed, at most 200 characters, may be empty). */
export interface OpenLink {
  screen: OpenScreen;
  q: string;
}

/** Event name of "a ship list arrived by link" (no payload; fetch it with `openApi.pendingFleetLink()`). */
export const FLEET_LINK_EVENT = 'fleet-link';

/**
 * A ship list from a `starorg-codex://fleet/import?ships=...` link (RSI+, or any website: untrusted
 * text), as lines for the import dialog's paste box: 1 to 200, each at most 100 characters
 * (src-tauri/src/fleetlink.rs). Nothing is checked or imported before the user does it.
 */
export interface FleetLink {
  ships: string[];
}

export interface OpenCommandMap {
  open_pending_link: [Record<string, never>, OpenLink | null];
  open_pending_fleet_link: [Record<string, never>, FleetLink | null];
}

const none = {} as Record<string, never>;

export const openApi = {
  /** The open link that arrived before the page listened (or since), cleared; null when none
   *  is waiting (or it is older than 10 minutes). Call on mount and on `OPEN_LINK_EVENT`. */
  pendingLink: () => call('open_pending_link', none),
  /** The ship list that arrived by link, cleared; null when none is waiting (or it is older than
   *  10 minutes). Call on mount and on `FLEET_LINK_EVENT`. */
  pendingFleetLink: () => call('open_pending_fleet_link', none),
};
