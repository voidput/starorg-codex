/**
 * LAN view in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default: a shipped build (every one has LAN view, `crate::lan::LAN_AVAILABLE`) on first
 * run: LAN view off, no device paired. Turning it on listens with no window open, and "Pair a
 * device" opens the sample's.
 * `?lan=unavailable`: a build without it (`--no-default-features`): `lan_status` answers the
 * Rust sample `lan_status_unavailable`, every other command fails with `not-implemented` and
 * the text the Rust side uses.
 *
 * `?lan=pairing` (renders of the LAN view card) and `&lan=on` (for the Settings tree renders):
 * a listening host with a pairing window open (the Rust samples `lan_status` and
 * `lan_pair_qr`, a fixed fake URL), and Cancel closes it. `&lan=disabled`: LAN view turned off
 * with paired devices (the "Pair a device" drawer's "Turn on LAN view"); turning it on listens
 * with no window open, and "Pair a device" opens the sample's. All go through the
 * demo, so an open window always has its QR code, as in a real build. The demo's window closes
 * two minutes after it opens (the sample's own time is long past), so the countdown shows.
 * Each window the demo opens has a code of its own, so "New code" shows a change.
 * `&lan=expired`: listening, the last window ran out ("Code expired", New code).
 * `&lan=expiring`: listening, a window with no device asking that runs out 3 s after the page
 * loads (the panel's own countdown, then the PC's "expired").
 * The demo lists a second device, allowed to press, last seen a while ago; Rename, Remove,
 * Remove all, the switches and the cockpit screen change the demo's list as the PC would.
 */
import type * as T from './types';

/** The text every refused command carries (as `crate::lan::NOT_AVAILABLE`). */
export const LAN_NOT_AVAILABLE = 'LAN view is not part of this build.';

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
  pair_ended: null,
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
  /** `&lan=expiring`: the first window runs out after this many ms, with no device asking. */
  expiresInMs?: number;
  /** No paired device (the default: first run). */
  noDevices?: boolean;
}

/** `s` with LAN view turned off: nothing listens, no window, no request. */
function turnedOff(s: T.LanStatus): T.LanStatus {
  return { ...s, settings: { ...s.settings, enabled: false }, state: 'off', url: null, pairing: null, pair_ended: null, request: null, streams: 0 };
}

/** The mock's LAN view for the `lan` URL parameter: the sample to answer and the demo, if any. */
/** The `lan` URL values with a demo of their own; any other value but `unavailable` is first run. */
const DEMOS = ['pairing', 'on', 'disabled', 'expired', 'expiring'];

export function lanMockFor(param: string | null, samples: { lan_status?: T.LanStatus; lan_status_unavailable?: T.LanStatus; lan_pair_qr?: T.LanPairQr | null }): { sample: T.LanStatus | undefined; demo: LanDemo | null } {
  const s = samples.lan_status;
  const start = (): Partial<LanDemo> => {
    if (!s) return {};
    if (param === 'disabled') return { start: turnedOff(s) };
    if (!DEMOS.includes(param ?? '')) return { start: { ...turnedOff(s), devices: [] }, noDevices: true };
    if (param === 'expired') return { start: { ...s, pairing: null, request: null, pair_ended: 'expired' } };
    if (param === 'expiring') return { start: { ...s, request: null }, expiresInMs: 3000 };
    return {};
  };
  const demo = param !== 'unavailable' && s ? { status: s, qr: samples.lan_pair_qr ?? null, ...start() } : null;
  return { sample: demo ? samples.lan_status : samples.lan_status_unavailable, demo };
}

export function createLanMock(sample: T.LanStatus | undefined, fail: (code: T.ErrorCode, message: string) => never, demo?: LanDemo | null) {
  if (demo) {
    // An open window closes two minutes from when it opened, as in a real build; each one has
    // a code of its own (fake, fixed: renders stay the same from run to run).
    const CODES = ['2345-6789', 'K7PX-3QRM', 'W9ZD-4TNF'];
    let opened = 0;
    const fresh = (s: T.LanStatus, ms = 120_000): T.LanStatus => {
      const c = structuredClone(s);
      if (c.pairing) {
        const i = opened++ % CODES.length;
        c.pairing.expires_ms = Date.now() + ms;
        c.pairing.code = CODES[i]!;
        if (i > 0) c.pairing.url = c.pairing.url.replace(/.$/, String.fromCharCode(65 + i));
        c.pair_ended = null;
      }
      return c;
    };
    let st = fresh(demo.start ?? demo.status, demo.expiresInMs);
    const second: T.LanDevice = { id: '8899aabbccddeeff', name: 'Test phone', added_ms: Date.now() - 3 * 86_400_000, last_seen_ms: Date.now() - 2 * 3_600_000, allow_actions: true, screens: false, screen: null, paired_by: 'code', connected: false };
    if (!demo.noDevices) st = { ...st, devices: [...st.devices, second] };
    // The PC's side of a window running out: gone, and said so.
    const now = (): T.LanStatus => {
      if (st.pairing && !st.request && Date.now() >= st.pairing.expires_ms) st = { ...st, pairing: null, pair_ended: 'expired' };
      return structuredClone(st);
    };
    const devices = (f: (d: T.LanDevice[]) => T.LanDevice[]) => {
      st = { ...st, devices: f(st.devices) };
      return now();
    };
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
        lan_pair_renew: () => {
          if (st.request) fail('invalid', 'A device is waiting to pair: accept or decline it first.');
          // A fresh window: no device has asked in it yet.
          st = { ...fresh(demo.status), settings: st.settings, request: null };
          return now();
        },
        lan_pair_qr: () => (st.pairing ? structuredClone(demo.qr) : null),
        lan_pair_cancel: () => {
          st = { ...st, pairing: null, pair_ended: null, request: null };
          return now();
        },
        lan_pair_decide: () => {
          st = { ...st, pairing: null, pair_ended: null, request: null };
          return now();
        },
        lan_device_update: (a?: { req?: T.LanDeviceUpdate }) => {
          const r = a?.req;
          return devices((list) => list.map((d) => (d.id === r?.id ? { ...d, name: r.name?.trim() || d.name, allow_actions: r.allow_actions ?? d.allow_actions, screens: r.screens ?? d.screens } : d)));
        },
        lan_device_screen: (a?: { req?: T.LanDeviceScreen }) => {
          const r = a?.req;
          if (r?.screen && !st.devices.find((d) => d.id === r.id)?.screens) fail('invalid', 'Turn on Screens on this device first.');
          return devices((list) => list.map((d) => (d.id === r?.id ? { ...d, screen: r.screen } : d)));
        },
        lan_device_remove: (a?: { req?: T.LanDeviceRef }) => devices((list) => list.filter((d) => d.id !== a?.req?.id)),
        lan_devices_clear: () => devices(() => []),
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
      lan_pair_renew: refuse,
      lan_pair_qr: () => null,
      lan_pair_cancel: () => status(),
      lan_pair_decide: refuse,
      lan_device_update: refuse,
      lan_device_screen: refuse,
      lan_device_remove: refuse,
      lan_devices_clear: refuse,
    },
  };
}
