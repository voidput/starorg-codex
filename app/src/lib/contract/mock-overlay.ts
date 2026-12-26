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
 * switch, sample data, the privacy switches and the Look (cosmetics) change the demo's state,
 * as in a real build: a cosmetic out of range is refused with the app's message, the size and
 * the URL with options follow the saved values, and Reset puts the demo's own values back.
 */
import type * as T from './types';
import { cosmeticsValid, obsSourceName, overlayUrl } from '../overlayCard.ts';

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

/** As `Privacy::sensitive_on`: `own_handle` is not listed while nothing serves a handle. */
const SENSITIVE: readonly (keyof T.OverlayPrivacy)[] = ['location', 'ship_name', 'crime_stat', 'other_names', 'shard'];

/** What the app's Browser Sources in OBS are named with (`crate::overlay::obs::SOURCE_PREFIX`). */
export const OBS_SOURCE_PREFIX = 'StarOrg Codex';

/** The refusal `views::apply` gives (app/src-tauri/src/overlay/views.rs). */
export const OVERLAY_SETTING_REFUSED = 'That overlay setting is not one the app knows, or a value is out of range.';

export function overlayMockFor(param: string | null, samples: { overlay_status?: T.OverlayStatus; overlay_status_no_page?: T.OverlayStatus; overlay_status_unavailable?: T.OverlayStatus }): { sample: T.OverlayStatus | undefined; demo: T.OverlayStatus | null } {
  const s = samples.overlay_status;
  const off = (o: T.OverlayStatus): T.OverlayStatus => ({ ...o, enabled: false, state: 'off', streams: 0, sample: false, sample_ends_ms: null, views: o.views.map((v) => ({ ...v, connected: { pages: 0 } })) });
  const demo = (param === 'unavailable' ? null : param === 'on' ? s : param === 'nopage' ? samples.overlay_status_no_page : s && off(s)) ?? null;
  return { sample: demo ?? samples.overlay_status_unavailable, demo };
}

export function createOverlayMock(sample: T.OverlayStatus | undefined, fail: (code: T.ErrorCode, message: string) => never, demo?: T.OverlayStatus | null, panelSource: (slot: string) => { name: string } | null = () => null) {
  if (demo) {
    let st: T.OverlayStatus = structuredClone(demo);
    const first = structuredClone(demo);
    const now = (): T.OverlayStatus => structuredClone(st);
    /** The fields the app works out from a view's settings. */
    const derive = (v: T.OverlayViewInfo) => {
      v.size = `${v.cosmetics.w} x ${v.cosmetics.h}`;
      v.url = overlayUrl(st.port, v.id, v.widgets, v.cosmetics, false);
      v.url_with_options = overlayUrl(st.port, v.id, v.widgets, v.cosmetics, true);
      v.sensitive = SENSITIVE.filter((k) => v.privacy[k]);
    };
    const view = (id: string) => st.views.find((v) => v.id === id) ?? fail('not-found', 'No such overlay.');
    let obs: T.OverlayObsInfo = { port: 4455, password_saved: false, password_store: null, source_prefix: OBS_SOURCE_PREFIX };
    const added = new Set<string>();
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
          if (r.cosmetics) {
            const c = { ...v.cosmetics, ...r.cosmetics };
            if (Object.keys(r.cosmetics).some((k) => !(k in v.cosmetics)) || !cosmeticsValid(c)) fail('invalid', OVERLAY_SETTING_REFUSED);
            v.cosmetics = c;
          }
          if (r.privacy) v.privacy = { ...v.privacy, ...r.privacy };
          if (r.widgets) v.widgets = { ...v.widgets, ...r.widgets };
          if (r.alerts) v.alerts = { ...v.alerts, ...r.alerts };
          if (r.sound) v.sound = { ...v.sound, ...r.sound };
          derive(v);
          v.changed = true;
          return now();
        },
        overlay_view_duplicate: () => now(),
        overlay_view_reset: (a?: { req?: T.OverlayViewRef }) => {
          const id = a?.req?.id ?? '';
          const orig = first.views.find((v) => v.id === id);
          const i = st.views.findIndex((v) => v.id === id);
          if (orig && i >= 0) st.views[i] = { ...structuredClone(orig), connected: st.views[i]!.connected };
          return now();
        },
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
        overlay_obs_info: () => ({ ...obs }),
        overlay_obs_add: (a?: { req?: T.OverlayObsAddRequest }) => {
          const r = a?.req;
          const panel = /^panel-[1-8]$/.test(r?.id ?? '');
          const src = panel ? panelSource(r!.id) : null;
          const v = panel ? (src ? { id: r!.id, name: src.name } : fail('not-found', 'No such overlay.')) : view(r?.id ?? '');
          // No OBS in the browser: the demo answers as OBS would on its first add, then updates.
          if (!r || r.port < 1 || r.port > 65535) fail('invalid', "OBS's WebSocket port is a number from 1 to 65535.");
          obs = { ...obs, port: r.port, password_saved: r.remember && (obs.password_saved || !!r.password), password_store: r.remember && (obs.password_saved || !!r.password) ? 'keyring' : null };
          const created = !added.has(v.id);
          added.add(v.id);
          const name = obsSourceName(v.id, v.name);
          const message = created ? `Added "${name}" to the scene "Scene" in OBS.` : `Updated "${name}" in OBS to show ${v.name}.`;
          return { created, scene: created ? 'Scene' : null, source_name: name, message: st.enabled ? message : `${message} Turn on Stream overlay ${panel ? '(Overlays & screens > Stream overlay)' : 'above'} so it shows something.`, info: { ...obs } };
        },
        overlay_obs_forget: () => {
          obs = { ...obs, password_saved: false, password_store: null };
          return { ...obs };
        },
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
      overlay_obs_info: refuse,
      overlay_obs_add: refuse,
      overlay_obs_forget: refuse,
    },
  };
}
