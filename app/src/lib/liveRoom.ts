/**
 * The Live telemetry page as the control room (TelemetryScreen.svelte): the live data is drawn by
 * one renderer, the cockpit viewer (DesignViewer.svelte), on the Now tab. Pure; node tests
 * (tests/liveroom.test.ts).
 *
 * - Which cockpit the page shows ("Shown here"): the one picked here (`LIVE_DESIGN_KEY`, beside
 *   the other windows' keys in lib/designer/viewer.ts), when it is still there (yours, a pack's or
 *   ready-made), else the ready-made "Full dashboard". A pick that is gone is kept in storage, so a
 *   pack read late still finds it.
 * - When the cockpit draws (`liveBody`): with a frame (live or a replay) and nothing that wins over
 *   it. Without a frame, or while the standby or the away card has something to say, the page's
 *   standby block (Cockpit.svelte) shows, as before.
 * - Its input (`liveInput`): view only during a replay or with "Cockpit buttons" off, else this
 *   window's own kind (a coarse pointer is touch). View only stops game presses alone: the page
 *   tabs stay (DesignViewer `embedded`).
 * - Its height (`liveFrameHeight`): the room left under it in the page's scroll area when the page
 *   is at its top, so the whole cockpit shows on open, within `LIVE_FRAME_MIN` and `LIVE_FRAME_MAX`.
 * - The "Connected" line (`connectedParts`): what receives the live data now, from the stores the
 *   page already reads; a part whose store has nothing yet is left out.
 */
import { BUILTIN_DESIGNS, builtinDesignOf } from './designer/builtins/designs.ts';
import type { Design } from './designer/designs.ts';
import type { InputKind } from './designer/shapes.ts';
import { pageHeight } from './designer/fit.ts';
import { VIEW_DESIGN_KEY, screenInput } from './designer/viewer.ts';

/** This page's window name in the cockpit keys (`VIEW_DESIGN_KEY`, `VIEW_PAGE_KEY`). */
export const LIVE_WIN = 'live';
/** The cockpit picked under "Shown here". */
export const LIVE_DESIGN_KEY = VIEW_DESIGN_KEY(LIVE_WIN);
/** Shown until another is picked, and in place of one that is gone. */
export const LIVE_DEFAULT_DESIGN = 'builtin-design-dashboard';

/** The ready-made Full dashboard (the first ready-made one, should it ever be renamed). */
export function liveDefault(): Design {
  return builtinDesignOf(LIVE_DEFAULT_DESIGN) ?? BUILTIN_DESIGNS[0]!.design;
}

/** The cockpit to draw: the saved one when it is there (`shown`: yours and the packs'; or a ready-made one), else Full dashboard. */
export function liveDesign(shown: readonly Design[], saved: string | null | undefined): Design {
  if (!saved) return liveDefault();
  return shown.find((d) => d.id === saved) ?? builtinDesignOf(saved) ?? liveDefault();
}

/** The saved cockpit is gone (only known once your designs and packs are read): Full dashboard shows in its place. */
export function liveDesignGone(shown: readonly Design[], saved: string | null | undefined, loaded: boolean): boolean {
  return !!saved && loaded && liveDesign(shown, saved).id !== saved;
}

export type LiveBody = 'cockpit' | 'standby';

/**
 * What the Now tab draws. The standby block (Cockpit.svelte) whenever it did before without a
 * frame: no frame yet, the standby (`hero`: starting, waiting, a problem, the link lost), the game
 * closed, or the menu or loading while not in a ship. Else the cockpit.
 */
export function liveBody(s: { hasFrame: boolean; hero: boolean; away: 'closed' | 'menu' | 'loading' | null; inShip: boolean }): LiveBody {
  if (!s.hasFrame || s.hero) return 'standby';
  if (s.away === 'closed' || (s.away !== null && !s.inShip)) return 'standby';
  return 'cockpit';
}

/** The embedded cockpit's input: nothing presses during a replay or with "Cockpit buttons" off. */
export function liveInput(o: { buttons: boolean; replay: boolean; coarse: boolean }): InputKind {
  return o.replay || !o.buttons ? 'view' : screenInput(null, o.coarse);
}

/** The embedded cockpit's least and greatest height (px): 18rem and 40rem. */
export const LIVE_FRAME_MIN = 288;
export const LIVE_FRAME_MAX = 640;

/**
 * The embedded cockpit's height (px): from its top to the bottom of the scroll area (`#main`) with
 * the page scrolled to its top, less `below` (what of its card sits under it). Null while nothing
 * is measured. `page`: the viewer's page area (its width, and the frame's height around it: page
 * tabs, padding). A page lower than 480 px that is not a strip would be laid out taller and scroll
 * inside the frame (designer/fit.ts `pageHeight`), cut on open: the frame is then lowered to the
 * tallest strip, shown whole, when that is not under the least height.
 */
export function liveFrameHeight(m: { areaTop: number; areaHeight: number; scrollTop: number; frameTop: number; below: number; page?: { width: number; chrome: number } | null }): number | null {
  const vals = [m.areaTop, m.areaHeight, m.scrollTop, m.frameTop, m.below];
  if (!vals.every(Number.isFinite) || m.areaHeight <= 0) return null;
  const room = Math.floor(m.areaHeight - (m.frameTop - m.areaTop + m.scrollTop) - m.below);
  const h = Math.min(LIVE_FRAME_MAX, Math.max(LIVE_FRAME_MIN, room));
  const p = m.page;
  if (!p || !(p.width > 0) || !(p.chrome >= 0)) return h;
  const inner = h - p.chrome;
  if (inner <= 0 || pageHeight(p.width, inner) === inner) return h;
  const strip = Math.floor(p.width / 3) + p.chrome;
  return strip >= LIVE_FRAME_MIN ? Math.min(h, strip) : h;
}

export type ConnectedId = 'windows' | 'devices' | 'relay' | 'bridge';
export interface ConnectedPart {
  id: ConnectedId;
  label: string;
  value: string;
  /** It receives the live data now. */
  active: boolean;
  /** Its page (nav.ts ids). */
  screen: 'tele-screens' | 'share-lan' | 'share-relay' | 'share-bridge';
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * The "Connected" line, in this order: cockpit windows open, phones and tablets, the team relay,
 * programs on this PC (the bridge). Null for a part: its store is not read (or the build lacks
 * it), and the part is left out.
 */
export function connectedParts(o: {
  windows: number | null;
  devices: readonly { connected: boolean }[] | null;
  relay: { sending: boolean; connected: boolean } | null;
  bridge: { state: 'off' | 'waiting' | 'listening' | 'port_in_use' | 'failed'; streams: number } | null;
}): ConnectedPart[] {
  const out: ConnectedPart[] = [];
  if (o.windows !== null) {
    const n = Math.max(0, o.windows);
    out.push({ id: 'windows', label: 'Cockpit windows', value: n ? plural(n, 'open', 'open') : 'none open', active: n > 0, screen: 'tele-screens' });
  }
  if (o.devices !== null) {
    const paired = o.devices.length;
    const on = o.devices.filter((d) => d.connected).length;
    out.push({ id: 'devices', label: 'Phones and tablets', value: paired === 0 ? 'none paired' : `${on} of ${paired} connected`, active: on > 0, screen: 'share-lan' });
  }
  if (o.relay !== null) {
    const value = !o.relay.sending ? 'not sharing' : o.relay.connected ? 'sharing' : 'connecting';
    out.push({ id: 'relay', label: 'Team relay', value, active: o.relay.sending && o.relay.connected, screen: 'share-relay' });
  }
  if (o.bridge !== null) {
    const b = o.bridge;
    const value = b.state === 'off' ? 'off' : b.state !== 'listening' ? 'not listening' : b.streams > 0 ? plural(b.streams, 'reading', 'reading') : 'none reading';
    out.push({ id: 'bridge', label: 'Programs on this PC', value, active: b.state === 'listening' && b.streams > 0, screen: 'share-bridge' });
  }
  return out;
}
