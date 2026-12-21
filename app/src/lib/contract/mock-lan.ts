/**
 * LAN view in the in-browser mock: a build without it, as every shipped build is
 * (`crate::lan::LAN_AVAILABLE`). `lan_status` answers the Rust sample `lan_status_unavailable`,
 * every other command fails with `not-implemented` and the text the Rust side uses. No JSON
 * import here, so node can load it.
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

export function createLanMock(sample: T.LanStatus | undefined, fail: (code: T.ErrorCode, message: string) => never) {
  const status = (): T.LanStatus => structuredClone(sample ?? UNAVAILABLE);
  const refuse = (): never => fail('not-implemented', LAN_NOT_AVAILABLE);
  return {
    handlers: {
      lan_status: () => status(),
      lan_configure: refuse,
      lan_pair_begin: refuse,
      lan_pair_cancel: () => status(),
      lan_pair_decide: refuse,
      lan_device_update: refuse,
      lan_device_remove: refuse,
      lan_devices_clear: refuse,
    },
  };
}
