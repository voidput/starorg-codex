/**
 * The stream overlay in contract form (app/src-tauri/src/contract/overlay.rs;
 * docs/plans/specs/obs-overlay.md): local OBS Browser Source pages of Live telemetry on
 * 127.0.0.1. Re-exported by types.ts.
 *
 * Every shipped build has it, off until the user turns it on. In a build without the app's
 * `overlay` feature `overlay_status` answers `available: false` and every change fails with
 * `not-implemented`; the window's card says it is not part of this build.
 */
import { call } from './client';
import type { Cosmetics } from '../overlay/types';

export type { Accent, Corner, Cosmetics, HideShow, OnOff, OverlayTheme, Stale, Style } from '../overlay/types';

/** Event name of [`OverlayEvent`]. */
export const OVERLAY_EVENT = 'overlay';

export type OverlayState = 'off' | 'waiting_for_telemetry' | 'listening' | 'port_in_use' | 'failed';

export type OverlayMinSeverity = 'info' | 'warn' | 'critical';

export interface OverlayWidgets {
  bar: boolean;
  /** Parts of the ship bar placed alone (the shields, hull-fuel and speed presets). */
  shields: boolean;
  hull_fuel: boolean;
  speed: boolean;
  alerts: boolean;
  mission: boolean;
  session: boolean;
}

/** Per overlay; saved and applied only in the app, never read from a URL. */
export interface OverlayPrivacy {
  earnings: boolean;
  mission_rewards: boolean;
  location: boolean;
  ship_name: boolean;
  crime_stat: boolean;
  own_handle: boolean;
  other_names: boolean;
  shard: boolean;
}

export interface OverlayAlertFilter {
  min_severity: OverlayMinSeverity;
  ship: boolean;
  combat: boolean;
  mission: boolean;
  session: boolean;
}

export interface OverlayConnected {
  pages: number;
}

export interface OverlayViewInfo {
  id: string;
  name: string;
  from: string | null;
  custom: boolean;
  changed: boolean;
  widgets: OverlayWidgets;
  cosmetics: Cosmetics;
  privacy: OverlayPrivacy;
  alerts: OverlayAlertFilter;
  /** The short OBS URL (the default copy). */
  url: string;
  url_with_options: string;
  /** `W x H` for OBS's Width and Height fields. */
  size: string;
  shows: string[];
  /** Sensitive switches that are on. */
  sensitive: string[];
  connected: OverlayConnected;
}

export interface OverlayStatus {
  available: boolean;
  enabled: boolean;
  port: number;
  state: OverlayState;
  error: string | null;
  telemetry_on: boolean;
  /** Listening, but no game channel to stream: none is set up and none streams now (pages draw nothing). */
  no_channel: boolean;
  /** Pages connected now. Live telemetry's stream runs for the overlay only while one is (and 10 s after the last left). */
  streams: number;
  max_streams: number;
  streams_per_id: number;
  sample: boolean;
  sample_ends_ms: number | null;
  views: OverlayViewInfo[];
}

export interface OverlayEvent {
  streams: number;
  sample: boolean;
}

export interface OverlayConfigureRequest {
  enabled: boolean;
  port: number;
}

/** Each group given replaces the keys it names; null leaves it as it is. */
export interface OverlayViewUpdate {
  id: string;
  widgets: Partial<OverlayWidgets> | null;
  cosmetics: Partial<Cosmetics> | null;
  privacy: Partial<OverlayPrivacy> | null;
  alerts: Partial<OverlayAlertFilter> | null;
}

export interface OverlayDuplicateRequest {
  from: string;
  to: string;
}

export interface OverlayViewRef {
  id: string;
}

export interface OverlayUrlRequest {
  id: string;
  with_options: boolean;
}

export interface OverlaySampleRequest {
  on: boolean;
}

export interface OverlayTestAlertRequest {
  id: string | null;
}

export interface OverlayCommandMap {
  overlay_status: [Record<string, never>, OverlayStatus];
  overlay_configure: [{ req: OverlayConfigureRequest }, OverlayStatus];
  overlay_views: [Record<string, never>, OverlayViewInfo[]];
  overlay_view_update: [{ req: OverlayViewUpdate }, OverlayStatus];
  overlay_view_duplicate: [{ req: OverlayDuplicateRequest }, OverlayStatus];
  overlay_view_reset: [{ req: OverlayViewRef }, OverlayStatus];
  overlay_url: [{ req: OverlayUrlRequest }, string];
  overlay_sample: [{ req: OverlaySampleRequest }, OverlayStatus];
  overlay_test_alert: [{ req: OverlayTestAlertRequest }, OverlayStatus];
}

/** Same order as `OVERLAY_COMMAND_NAMES` in contract/overlay.rs (a Rust test compares them). */
export const OVERLAY_COMMANDS = [
  'overlay_status',
  'overlay_configure',
  'overlay_views',
  'overlay_view_update',
  'overlay_view_duplicate',
  'overlay_view_reset',
  'overlay_url',
  'overlay_sample',
  'overlay_test_alert',
] as const satisfies readonly (keyof OverlayCommandMap)[];

const none = {} as Record<string, never>;

export const overlayApi = {
  status: () => call('overlay_status', none),
  configure: (enabled: boolean, port: number) => call('overlay_configure', { req: { enabled, port } }),
  update: (req: OverlayViewUpdate) => call('overlay_view_update', { req }),
  duplicate: (from: string, to: string) => call('overlay_view_duplicate', { req: { from, to } }),
  reset: (id: string) => call('overlay_view_reset', { req: { id } }),
  url: (id: string, withOptions: boolean) => call('overlay_url', { req: { id, with_options: withOptions } }),
  sample: (on: boolean) => call('overlay_sample', { req: { on } }),
  testAlert: (id: string | null) => call('overlay_test_alert', { req: { id } }),
};
