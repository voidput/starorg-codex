/**
 * LAN view in contract form (app/src-tauri/src/contract/lan.rs; docs/plans/specs/telemetry-lan-view.md):
 * the PC side of showing Live telemetry on the player's own phone or tablet. Re-exported by
 * types.ts.
 *
 * Every shipped build has it, off until the user turns it on. In a build without the app's
 * `lan` feature `lan_status` answers `available: false` and every change fails with
 * `not-implemented`; the window shows no LAN control.
 */
import { call } from './client';

/** Event name of [`LanEvent`]. */
export const LAN_EVENT = 'lan';

export interface LanSettings {
  enabled: boolean;
  /** A typed private IPv4 address of this PC; null: automatic (the PC's address on its default route). */
  bind: string | null;
  port: number;
}

/** Where the address in use comes from: found by the app, or typed. */
export type LanAddressSource = 'automatic' | 'manual';

export type LanState = 'off' | 'waiting_for_telemetry' | 'no_address' | 'listening' | 'port_in_use' | 'address_gone' | 'failed';

export interface LanDevice {
  id: string;
  name: string;
  added_ms: number;
  last_seen_ms: number | null;
  /** "Allow actions" for this device (stage 5): off when paired; turned on only on the PC, after a confirmation. */
  allow_actions: boolean;
  /** "Screens on this device": it may list and show screen designs. */
  screens: boolean;
  /** The cockpit screen the PC set for it (`lan_device_screen`); null: the device chooses. */
  screen: string | null;
  /** `qr` or `code`. */
  paired_by: string;
  connected: boolean;
}

/** An open pairing window. Carries the pairing secrets: show it, never log it. */
export interface LanPairing {
  url: string;
  plain_url: string;
  /** `XXXX-XXXX`. */
  code: string;
  expires_ms: number;
}

/**
 * The open pairing window's URL as a QR code (`lan_pair_qr`): an SVG drawn in Rust, black on
 * white. Show it only as an `<img>` data URL (`lanQrSrc`, lib/lanQr.ts), never as markup; it carries the
 * pairing secret: never log it.
 */
export interface LanPairQr {
  svg: string;
  /** The window's `expires_ms`. */
  expires_ms: number;
}

/** A device waiting for Accept or Decline. */
export interface LanPairRequest {
  request: string;
  name: string;
  /** Four digits the device shows too. */
  check: string;
  from: string;
}

/** `LanStatus.pair_ended`. */
export type LanPairEnded = 'expired' | 'locked';

export interface LanStatus {
  available: boolean;
  settings: LanSettings;
  state: LanState;
  /** The address in use (or last tried; a typed one while not started); null: none found yet. */
  address: string | null;
  address_source: LanAddressSource;
  url: string | null;
  error: string | null;
  telemetry_on: boolean;
  devices: LanDevice[];
  max_devices: number;
  pairing: LanPairing | null;
  /**
   * How the last pairing window ended, while none is open and the PC still shows it: its time
   * ran out (`expired`) or too many wrong codes closed it (`locked`). Null after Cancel (or the
   * drawer closing), for a used, replaced or cancelled window, and 15 minutes after it ended.
   */
  pair_ended: LanPairEnded | null;
  request: LanPairRequest | null;
  streams: number;
  never_served: string[];
}

export interface LanEvent {
  request: LanPairRequest | null;
}

export interface LanConfigureRequest {
  settings: LanSettings;
}

export interface LanDecideRequest {
  request: string;
  accept: boolean;
  /** With `accept`: "Screens on this device" from the start. */
  screens: boolean;
}

export interface LanDeviceUpdate {
  id: string;
  name: string | null;
  allow_actions: boolean | null;
  screens: boolean | null;
}

export interface LanDeviceScreen {
  id: string;
  /** A ready-made screen's id or one of the user's (not a pack's); null: the device chooses. */
  screen: string | null;
}

export interface LanDeviceRef {
  id: string;
}

export interface LanCommandMap {
  lan_status: [Record<string, never>, LanStatus];
  lan_configure: [{ req: LanConfigureRequest }, LanStatus];
  lan_pair_begin: [Record<string, never>, LanStatus];
  lan_pair_renew: [Record<string, never>, LanStatus];
  lan_pair_qr: [Record<string, never>, LanPairQr | null];
  lan_pair_cancel: [Record<string, never>, LanStatus];
  lan_pair_decide: [{ req: LanDecideRequest }, LanStatus];
  lan_device_update: [{ req: LanDeviceUpdate }, LanStatus];
  lan_device_screen: [{ req: LanDeviceScreen }, LanStatus];
  lan_device_remove: [{ req: LanDeviceRef }, LanStatus];
  lan_devices_clear: [Record<string, never>, LanStatus];
}

/** Same order as `LAN_COMMAND_NAMES` in contract/lan.rs (a Rust test compares them). */
export const LAN_COMMANDS = [
  'lan_status',
  'lan_configure',
  'lan_pair_begin',
  'lan_pair_renew',
  'lan_pair_qr',
  'lan_pair_cancel',
  'lan_pair_decide',
  'lan_device_update',
  'lan_device_screen',
  'lan_device_remove',
  'lan_devices_clear',
] as const satisfies readonly (keyof LanCommandMap)[];

const none = {} as Record<string, never>;

export const lanApi = {
  status: () => call('lan_status', none),
  configure: (settings: LanSettings) => call('lan_configure', { req: { settings } }),
  pairBegin: () => call('lan_pair_begin', none),
  pairRenew: () => call('lan_pair_renew', none),
  pairQr: () => call('lan_pair_qr', none),
  pairCancel: () => call('lan_pair_cancel', none),
  decide: (request: string, accept: boolean, screens = false) => call('lan_pair_decide', { req: { request, accept, screens } }),
  rename: (id: string, name: string) => call('lan_device_update', { req: { id, name, allow_actions: null, screens: null } }),
  allowActions: (id: string, on: boolean) => call('lan_device_update', { req: { id, name: null, allow_actions: on, screens: null } }),
  screens: (id: string, on: boolean) => call('lan_device_update', { req: { id, name: null, allow_actions: null, screens: on } }),
  /** Opens that screen on the device at once, or when it comes back; the same one again too. */
  deviceScreen: (id: string, screen: string | null) => call('lan_device_screen', { req: { id, screen } }),
  remove: (id: string) => call('lan_device_remove', { req: { id } }),
  clear: () => call('lan_devices_clear', none),
};
