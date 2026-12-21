/**
 * LAN view in the in-browser mock: a build without it, as every shipped build is
 * (`crate::lan::LAN_AVAILABLE`). `lan_status` answers the Rust sample `lan_status_unavailable`,
 * every other command fails with `not-implemented` and the text the Rust side uses. No JSON
 * import here, so node can load it.
 *
 * `?lan=pairing` (renders of the developer card): a listening host with a pairing window open
 * (the Rust samples `lan_status` and `lan_pair_qr`, a fixed fake URL), and Cancel closes it.
 */
import type * as T from './types';

/** The text every refused command carries (as `crate::lan::NOT_AVAILABLE`). */
export const LAN_NOT_AVAILABLE = 'LAN view is not available in this version.';

const UNAVAILABLE: T.LanStatus = {
  available: false,
  settings: { enabled: false, bind: null, port: 8766 },
  state: 'off',
  address: null,
  address_source: 'automatic',
  url: null,
  error: null,
  telemetry_on: false,
  devices: [],
  max_devices: 0,
  pairing: null,
  request: null,
  streams: 0,
  never_served: [],
};

export interface LanDemo {
  /** A listening host with a pairing window open. */
  status: T.LanStatus;
  /** Its QR code. */
  qr: T.LanPairQr | null;
}

export function createLanMock(sample: T.LanStatus | undefined, fail: (code: T.ErrorCode, message: string) => never, demo?: LanDemo | null) {
  if (demo) {
    let st = structuredClone(demo.status);
    const now = (): T.LanStatus => structuredClone(st);
    return {
      handlers: {
        lan_status: now,
        lan_configure: () => now(),
        lan_pair_begin: () => {
          st = structuredClone(demo.status);
          return now();
        },
        lan_pair_qr: () => (st.pairing ? structuredClone(demo.qr) : null),
        lan_pair_cancel: () => {
          st = { ...st, pairing: null, request: null };
          return now();
        },
        lan_pair_decide: () => {
          st = { ...st, pairing: null, request: null };
          return now();
        },
        lan_device_update: () => now(),
        lan_device_remove: () => now(),
        lan_devices_clear: () => now(),
      },
    };
  }
  const status = (): T.LanStatus => structuredClone(sample ?? UNAVAILABLE);
  const refuse = (): never => fail('not-implemented', LAN_NOT_AVAILABLE);
  return {
    handlers: {
      lan_status: () => status(),
      lan_configure: refuse,
      lan_pair_begin: refuse,
      lan_pair_qr: () => null,
      lan_pair_cancel: () => status(),
      lan_pair_decide: refuse,
      lan_device_update: refuse,
      lan_device_remove: refuse,
      lan_devices_clear: refuse,
    },
  };
}
