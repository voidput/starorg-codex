/**
 * The cockpit layouts file in contract form (app/src-tauri/src/contract/cockpit.rs;
 * docs/plans/specs/telemetry-interactive-cockpit.md section 5): the user's panels, looks and
 * layouts in `cockpit-layouts.json` beside `app.json`, owned by Rust. Rust checks the envelope
 * and caps only; lib/designer/store.svelte.ts rebuilds every panel and look by allowlist on
 * each load. Re-exported by types.ts.
 */
import { call } from './client';

/** Event name of a save made by one window (payload `CockpitLayoutsEvent`). */
export const COCKPIT_LAYOUTS_EVENT = 'cockpit-layouts';
/** Largest document, as written. */
export const COCKPIT_LAYOUTS_MAX_BYTES = 1048576;

/** What was found on disk: no file yet, a document, one made by a newer version (not read, never written over), or a damaged one (read as empty; the next save keeps a copy). */
export type CockpitFileState = 'none' | 'ok' | 'newer' | 'damaged';

/** Any JSON value (the bodies Rust keeps as they came). */
export type CockpitJson = null | boolean | number | string | CockpitJson[] | { [k: string]: CockpitJson };
export type CockpitObject = { [k: string]: CockpitJson };

export interface CockpitDoc {
  v: number;
  rev: number;
  /** Panel id -> panel document (untrusted until parsePanel rebuilt it). */
  panels: Record<string, CockpitObject>;
  /** Look id -> look document (untrusted until parseLook rebuilt it). */
  looks: Record<string, CockpitObject>;
  layouts: CockpitObject[];
  /** Panel overlay sources by slot (`panel-1`..`panel-8`; lib/designer/overlaySources.ts). */
  overlays?: Record<string, CockpitObject>;
  /** Overlay designs by slot (`overlay-1`..`overlay-8`; lib/designer/overlayDesigns.ts). */
  overlay_designs?: Record<string, CockpitObject>;
  /** What the last Replace of an assistant's draft wrote over (lib/designer/drafts.ts); absent: nothing to bring back. */
  before?: CockpitObject;
  /** The header row above every page: `{ default?, by_window? }` (lib/designer/headers.ts); absent: none. */
  headers?: CockpitObject;
}

export interface CockpitLayoutsView {
  doc: CockpitDoc;
  state: CockpitFileState;
}

/** The whole document and the `rev` it was made from (`stale` when another window saved since). */
export interface CockpitLayoutsSave {
  doc: CockpitDoc;
  base_rev: number;
}

export interface CockpitLayoutsEvent {
  from: string;
  rev: number;
}

export interface CockpitCommandMap {
  cockpit_layouts_get: [Record<string, never>, CockpitLayoutsView];
  cockpit_layouts_save: [{ req: CockpitLayoutsSave }, CockpitLayoutsView];
}

/** Same order as `COCKPIT_COMMAND_NAMES` in contract/cockpit.rs (a Rust test compares them). */
export const COCKPIT_COMMANDS = [
  'cockpit_layouts_get',
  'cockpit_layouts_save',
] as const satisfies readonly (keyof CockpitCommandMap)[];

const none = {} as Record<string, never>;

export const cockpitApi = {
  layouts: () => call('cockpit_layouts_get', none),
  /** The main window only (the display may read, never save). */
  saveLayouts: (req: CockpitLayoutsSave) => call('cockpit_layouts_save', { req }),
};
