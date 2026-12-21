/**
 * LAN view in the in-browser mock: a build without it, as every shipped build is
 * (`crate::lan::LAN_AVAILABLE`). `lan_status` answers the Rust sample `lan_status_unavailable`,
 * every other command fails with `not-implemented` and the text the Rust side uses. No JSON
 * import here, so node can load it.
 *
 * `?lan=pairing` (renders of the developer card) and `&lan=on` (a build with LAN view, for the
 * Settings tree renders): a listening host with a pairing window open (the Rust samples
 * `lan_status` and `lan_pair_qr`, a fixed fake URL), and Cancel closes it. `&lan=disabled`: the
 * same build with LAN view turned off (the "Pair a device" drawer's "Turn on LAN view"); turning
 * it on listens with no window open, and "Pair a device" opens the sample's. All go through the
 * demo, so an open window always has its QR code, as in a real build. The demo's window closes
 * two minutes after it opens (the sample's own time is long past), so the countdown shows.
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
  /** The status to start from, when not `status` (`&lan=disabled`: turned off). */
  start?: T.LanStatus;
}

/** `s` with LAN view turned off: nothing listens, no window, no request. */
function turnedOff(s: T.LanStatus): T.LanStatus {
  return { ...s, settings: { ...s.settings, enabled: false }, state: 'off', url: null, pairing: null, request: null, streams: 0 };
}

/** The mock's LAN view for the `lan` URL parameter: the sample to answer and the demo, if any. */
export function lanMockFor(param: string | null, samples: { lan_status?: T.LanStatus; lan_status_unavailable?: T.LanStatus; lan_pair_qr?: T.LanPairQr | null }): { sample: T.LanStatus | undefined; demo: LanDemo | null } {
  const s = samples.lan_status;
  const demo = (param === 'pairing' || param === 'on' || param === 'disabled') && s ? { status: s, qr: samples.lan_pair_qr ?? null, ...(param === 'disabled' ? { start: turnedOff(s) } : {}) } : null;
  return { sample: demo ? samples.lan_status : samples.lan_status_unavailable, demo };
}

export function createLanMock(sample: T.LanStatus | undefined, fail: (code: T.ErrorCode, message: string) => never, demo?: LanDemo | null) {
  if (demo) {
    // An open window closes two minutes from when it opened, as in a real build.
    const fresh = (s: T.LanStatus): T.LanStatus => {
      const c = structuredClone(s);
      if (c.pairing) c.pairing.expires_ms = Date.now() + 120_000;
      return c;
    };
    let st = fresh(demo.start ?? demo.status);
    const now = (): T.LanStatus => structuredClone(st);
    return {
      handlers: {
        lan_status: now,
        lan_configure: (a?: { req?: { settings?: T.LanSettings } }) => {
          const next = a?.req?.settings;
          if (next) st = next.enabled ? { ...st, settings: next, state: 'listening', url: demo.status.url, address: demo.status.address } : turnedOff({ ...st, settings: next });
          return now();
        },
        lan_pair_begin: () => {
          st = { ...fresh(demo.status), settings: st.settings };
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
