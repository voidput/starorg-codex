/**
 * The stream overlay in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default: a shipped build (every one has the overlay, `crate::overlay::OVERLAY_AVAILABLE`)
 * with the overlay switched off (the Rust sample `overlay_status`, turned off, no page
 * connected). `&overlay=unavailable`: a build without it (`--no-default-features`):
 * `overlay_status` answers the Rust sample `overlay_status_unavailable`, every other command
 * fails with `not-implemented` and the text the Rust side uses.
 *
 * `&overlay=on` (renders of the card): switched on and listening (the Rust sample
 * `overlay_status`). `&overlay=nopage`: the same, listening with no OBS page connected (the
 * Rust sample `overlay_status_no_page`: no stream runs for the overlay). In each demo the
 * switch, sample data and the privacy switches change the demo's state, as in a real build.
 */
import type * as T from './types';

/** The text every refused command carries (as `crate::overlay::NOT_AVAILABLE`). */
export const OVERLAY_NOT_AVAILABLE = 'The stream overlay is not part of this build.';

const UNAVAILABLE: T.OverlayStatus = {
  available: false,
  enabled: false,
  port: 8768,
  state: 'off',
  error: null,
  telemetry_on: false,
  no_channel: false,
  streams: 0,
  max_streams: 0,
  streams_per_id: 0,
  sample: false,
  sample_ends_ms: null,
  views: [],
};

const SENSITIVE: readonly (keyof T.OverlayPrivacy)[] = ['location', 'ship_name', 'crime_stat', 'own_handle', 'other_names', 'shard'];

export function overlayMockFor(param: string | null, samples: { overlay_status?: T.OverlayStatus; overlay_status_no_page?: T.OverlayStatus; overlay_status_unavailable?: T.OverlayStatus }): { sample: T.OverlayStatus | undefined; demo: T.OverlayStatus | null } {
  const s = samples.overlay_status;
  const off = (o: T.OverlayStatus): T.OverlayStatus => ({ ...o, enabled: false, state: 'off', streams: 0, sample: false, sample_ends_ms: null, views: o.views.map((v) => ({ ...v, connected: { pages: 0 } })) });
  const demo = (param === 'unavailable' ? null : param === 'on' ? s : param === 'nopage' ? samples.overlay_status_no_page : s && off(s)) ?? null;
  return { sample: demo ?? samples.overlay_status_unavailable, demo };
}

export function createOverlayMock(sample: T.OverlayStatus | undefined, fail: (code: T.ErrorCode, message: string) => never, demo?: T.OverlayStatus | null) {
  if (demo) {
    let st: T.OverlayStatus = structuredClone(demo);
    const now = (): T.OverlayStatus => structuredClone(st);
    const view = (id: string) => st.views.find((v) => v.id === id) ?? fail('not-found', 'No such overlay.');
    return {
      handlers: {
        overlay_status: now,
        overlay_configure: (a?: { req?: T.OverlayConfigureRequest }) => {
          const r = a?.req;
          if (r) st = { ...st, enabled: r.enabled, port: r.port, state: r.enabled ? 'listening' : 'off', streams: r.enabled ? st.streams : 0 };
          return now();
        },
        overlay_views: () => now().views,
        overlay_view_update: (a?: { req?: T.OverlayViewUpdate }) => {
          const r = a?.req;
          if (!r) return now();
          const v = view(r.id);
          if (r.privacy) v.privacy = { ...v.privacy, ...r.privacy };
          if (r.cosmetics) v.cosmetics = { ...v.cosmetics, ...r.cosmetics };
          if (r.widgets) v.widgets = { ...v.widgets, ...r.widgets };
          if (r.alerts) v.alerts = { ...v.alerts, ...r.alerts };
          v.sensitive = SENSITIVE.filter((k) => v.privacy[k]);
          v.changed = true;
          return now();
        },
        overlay_view_duplicate: () => now(),
        overlay_view_reset: () => now(),
        overlay_url: (a?: { req?: T.OverlayUrlRequest }) => {
          const v = view(a?.req?.id ?? '');
          return a?.req?.with_options ? v.url_with_options : v.url;
        },
        overlay_sample: (a?: { req?: T.OverlaySampleRequest }) => {
          const on = !!a?.req?.on;
          st = { ...st, sample: on, sample_ends_ms: on ? Date.now() + 300_000 : null };
          return now();
        },
        overlay_test_alert: () => now(),
      },
    };
  }
  const status = (): T.OverlayStatus => structuredClone(sample ?? UNAVAILABLE);
  const refuse = (): never => fail('not-implemented', OVERLAY_NOT_AVAILABLE);
  return {
    handlers: {
      overlay_status: () => status(),
      overlay_configure: refuse,
      overlay_views: () => [],
      overlay_view_update: refuse,
      overlay_view_duplicate: refuse,
      overlay_view_reset: refuse,
      overlay_url: refuse,
      overlay_sample: refuse,
      overlay_test_alert: refuse,
    },
  };
}
