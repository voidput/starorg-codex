/**
 * What the game overlay's own page is sent in the in-browser mock when it is asked to arrange:
 * `game-overlay.html?arrange` plays the shared fixture's message; `?arrange=<ready-made overlay>`
 * one of the ready-made overlays (`stream`: any id of builtins/overlays.ts without its prefix) on
 * the browser's own window as the monitor; `?arrange=new` an empty one (New overlay on screen);
 * `&look=<id>` another look for it. `&obs`: the stream overlay is on (`&obs=off`: the build has it,
 * its switch is off); `&answer=conflict|full|error`: what a save is answered; `&idle=<s>`: the
 * time without input; `&nokeys`; `&draft`: something was kept; `&unmet`: the drawer offers none of
 * the parts that need something (lib/designer/partConditions.ts), as with no relay room and Navigation off.
 * `&cockpit=<ship>`: that ship's cockpit guides (lib/designer/cockpitZones.ts).
 * `&live`: first the live overlay as the host sends it (fixtures/game-overlay-page.json), and arranging
 * only when `__arrangeNow()` is called, with the host's `gone` before it; after its end a round as ever.
 */
import type { ArrangeOutcome, ArrangeStart, GameOverlayMessage } from './gameOverlay';

const ANSWERS: Record<string, ArrangeOutcome> = {
  conflict: { ok: false, why: 'conflict', message: 'This overlay was changed in the app meanwhile.' },
  full: { ok: false, why: 'full', message: 'You have 8 overlays: delete one in the app first.' },
  error: { ok: false, why: 'error', message: 'Not saved: the file is read-only.' },
};

export interface MockArrangePage {
  start: () => Promise<ArrangeStart>;
  idleS?: number;
  answer?: ArrangeOutcome;
  /** `&live`: the live overlay's messages, sent before arranging and again after it. */
  live?: () => Promise<GameOverlayMessage[]>;
}

const liveRound = async (): Promise<GameOverlayMessage[]> => {
  const list = (await import('../../../../fixtures/game-overlay-page.json')).default as unknown as GameOverlayMessage[];
  return ['hello', 'place', 'view'].map((k) => structuredClone(list.find((m) => m.kind === k)!));
};

export function mockArrangePage(params: URLSearchParams): MockArrangePage | null {
  const which = params.get('arrange');
  if (which === null || typeof location === 'undefined' || !location.pathname.endsWith('game-overlay.html')) return null;
  const idle = Number(params.get('idle'));
  return { start: () => start(which, params), ...(params.has('live') ? { live: liveRound } : {}), ...(idle > 0 ? { idleS: idle } : {}), ...(ANSWERS[params.get('answer') ?? ''] ? { answer: ANSWERS[params.get('answer')!] } : {}) };
}

async function start(which: string, params: URLSearchParams): Promise<ArrangeStart> {
  if (!which) {
    const f = (await import('../../../../fixtures/game-overlay-arrange.json')).default;
    return structuredClone(f.to_page.find((m) => m.kind === 'arrange')!.data) as unknown as ArrangeStart;
  }
  const { BUILTIN_OVERLAYS } = await import('../designer/builtins/overlays');
  const { arrangeKit, toScreen } = await import('../designer/overlayArrange');
  const { newOnScreen } = await import('../designer/overlayDesigns');
  const monitor = { name: 'DP-2', w: window.innerWidth, h: window.innerHeight };
  // `new`: New overlay on screen, an empty one of the monitor's shape.
  const d = which === 'new' ? newOnScreen('overlay-2', 'My overlay', monitor) : { ...structuredClone(BUILTIN_OVERLAYS.find((b) => b.design.id === `builtin-overlay-${which}`)?.design ?? BUILTIN_OVERLAYS[0]!.design), id: 'overlay-2' };
  if (params.get('look')) d.look = params.get('look')!;
  // As game_overlay/fit.rs with "keep" in the middle of the monitor, whole.
  const k = Math.min(monitor.w / d.w, monitor.h / d.h);
  const left = (monitor.w - d.w * k) / 2;
  const top = (monitor.h - d.h * k) / 2;
  const rects = Object.fromEntries(d.pages.map((p) => [p.id, Object.fromEntries(p.parts.map((x) => [x.id, [left + x.x * d.w * k, top + x.y * d.h * k, x.w * d.w * k, x.h * d.h * k] as [number, number, number, number]]))]));
  // Every part is offered, as in a picture; `unmet`: none of the parts that need something is.
  const { NO_FACTS } = await import('../designer/partConditions');
  const kit = arrangeKit(d, { own: {}, panels: {}, looks: {}, packs: [] }, !params.has('obs') ? null : params.get('obs') === 'off' ? 'off' : 'on', params.has('unmet') ? NO_FACTS : undefined, params.get('cockpit') ? { ship: params.get('cockpit')!, fov: null } : null);
  const draft = params.has('draft') ? toScreen({ ...d, pages: d.pages.map((p, i) => (i ? p : { ...p, parts: p.parts.slice(1) })) }, { monitor, k, rects }) : null;
  return { session: 7, slot: 'overlay-2', monitor, k, page: d.pages[0]!.id, rects, keys: !params.has('nokeys'), idle_s: 120, kit, draft };
}
