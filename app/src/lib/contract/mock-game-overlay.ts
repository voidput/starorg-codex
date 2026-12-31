/**
 * The game overlay in the in-browser mock. No JSON import here, so node can load it.
 *
 * Off by default (the Rust sample `game_overlay_status`). `&gameoverlay=<scene>` starts in one of
 * the page's states, from the Rust samples (`scenes()` in tests_game_overlay.rs): off,
 * telemetry-off, no-design, library-missing, library-missing-kde, library-too-old, desktop-cannot,
 * rule, game-not-running, game-not-in-front, hidden, opening, nothing-to-show,
 * page-failed, error, stopped, shown, monitor-missing, preview. The buttons change it as in the app; the
 * browser has no game, so a switch turned on waits for one.
 *
 * Arrange on screen: `&gameoverlay=arrange` (`arrange-saving`, `arrange-draft`) for the app's pages;
 * the button starts it too, without a window. `game-overlay.html?arrange` is that window's page
 * (mock-arrange.ts gives its message): it is answered here as the host and the app would.
 */
import type { MockArrangePage } from './mock-arrange';
import type { ArrangeEnd, ArrangeOutcome, GameFov, GameOverlayArrangeMessage, GameOverlayCommandMap, GameOverlayMessage, GameOverlayPatch, GameOverlayPrefs, GameOverlayStatus } from './gameOverlay';

type Handlers = { [K in keyof GameOverlayCommandMap]: (args: GameOverlayCommandMap[K][0]) => GameOverlayCommandMap[K][1] };

/** How long a preview shows (`PREVIEW_MS` in game_overlay/host.rs). */
export const GAME_OVERLAY_PREVIEW_S = 20;
/** Without input arranging ends after this long, counted down from the last 30 s (game_overlay/arrange.rs). */
export const ARRANGE_IDLE_S = 120;
export const ARRANGE_WARN_S = 30;

const DEFAULTS: GameOverlayPrefs = {
  enabled: false,
  design: null,
  monitor_name: null,
  monitor_x: null,
  monitor_y: null,
  scale: 1,
  opacity: 1,
  fit: 'keep',
  anchor: 'center',
  crime_stat: false,
  front_only: true,
};

const between = (lo: number, hi: number) => (v: unknown) => typeof v === 'number' && v >= lo && v <= hi;
const whole = (v: unknown) => Number.isSafeInteger(v);
const flag = (v: unknown) => typeof v === 'boolean';
const one = (...of: string[]) => (v: unknown) => of.includes(v as string);

/** The values a setting can have (`GameOverlayPrefs::with` in starorg-core's config.rs). */
const CAN: Record<keyof GameOverlayPrefs, (v: unknown) => boolean> = {
  enabled: flag,
  design: (v) => typeof v === 'string' && /^overlay-[1-8]$/.test(v),
  monitor_name: (v) => typeof v === 'string',
  monitor_x: whole,
  monitor_y: whole,
  scale: between(0.25, 2),
  opacity: between(0.2, 1),
  fit: one('keep', 'spread'),
  anchor: one('top-left', 'top', 'top-right', 'left', 'center', 'right', 'bottom-left', 'bottom', 'bottom-right'),
  crime_stat: flag,
  front_only: flag,
};

export function createGameOverlayMock(
  samples: { game_overlay_status?: GameOverlayStatus; game_overlay_fov?: GameFov; game_overlay_scenes?: Record<string, GameOverlayStatus> },
  param: string | null,
  fail: (code: 'invalid' | 'not-found', message: string) => never,
  /** Whether an overlay is saved in this place; every place counts when the caller cannot say. */
  hasDesign: (slot: string) => boolean = () => true,
  /** The overlay window's page: what it is sent when it listens, and the app's answer to a save. */
  page: MockArrangePage | null = null,
) {
  const scenes = samples.game_overlay_scenes;
  let st: GameOverlayStatus | undefined = structuredClone(scenes?.[param ?? ''] ?? samples.game_overlay_status);
  if (st && param?.startsWith('arrange') && !scenes?.[param]) {
    const shown = structuredClone(scenes?.shown ?? st);
    const slot = shown.prefs.design ?? 'overlay-1';
    st = param === 'arrange-draft' ? { ...shown, arrange: null, arrange_draft: slot } : { ...shown, state: 'arrange', reason: null, arrange: { session: 7, slot, phase: param === 'arrange-saving' ? 'saving' : 'on', idle_left_s: null }, arrange_draft: null };
  }
  const listeners = new Set<(s: GameOverlayStatus) => void>();
  let timer: ReturnType<typeof setTimeout> | undefined;

  const now = () => structuredClone(st ?? fail('invalid', 'This build has no game overlay sample.'));
  const put = (change: Partial<GameOverlayStatus>) => {
    st = { ...now(), ...change };
    listeners.forEach((l) => l(now()));
    return now();
  };
  /** What the settings alone give, without a game. */
  const idle = (prefs: GameOverlayPrefs): Partial<GameOverlayStatus> => ({
    prefs,
    state: prefs.enabled ? 'waiting' : 'off',
    reason: !prefs.enabled ? 'off' : !prefs.design ? 'no-design' : st?.rule_installed === false ? 'library-missing' : 'game-not-running',
    preview_left_s: null,
    error: null,
  });
  const tick = () => {
    const left = (st?.preview_left_s ?? 0) - 1;
    if (st?.state !== 'preview') return;
    if (left <= 0) return void put(idle(st.prefs));
    put({ preview_left_s: left });
    timer = setTimeout(tick, 1000);
  };

  // ---- Arrange on screen
  const toMain = new Set<(m: GameOverlayArrangeMessage) => void>();
  const toPage = new Set<(m: GameOverlayMessage) => void>();
  let sessions = st?.arrange?.session ?? 0;
  let draft: unknown = null;
  let quiet = 0;
  let clock: ReturnType<typeof setInterval> | undefined;
  const send = (m: GameOverlayMessage) => toPage.forEach((f) => f(structuredClone(m)));
  const phase = (to: 'on' | 'saving') => st?.arrange && put({ arrange: { ...st.arrange, phase: to } });
  /** The mode is on and it is this one, as the host checks each time. */
  const mine = (session: number) => {
    const a = st?.arrange;
    if (!a || a.session !== session) return fail('invalid', 'Nothing is being arranged.');
    return a;
  };
  const endArrange = (why: ArrangeEnd) => {
    const a = st?.arrange;
    if (!a) return now();
    clearInterval(clock);
    late = a.phase === 'saving' && why !== 'saved' ? a.session : null;
    const kept = why === 'saved' || why === 'cancel' || why === 'editor' || why === 'design-gone' ? null : draft;
    draft = null;
    const s = put({ ...idle(now().prefs), arrange: null, arrange_draft: kept ? a.slot : null });
    send({ kind: 'arrange-end', data: { why } });
    // The host's next round: hello, place, view.
    if (page?.live) void page.live().then((l) => l.forEach(send));
    toMain.forEach((f) => f({ kind: 'ended', data: { slot: a.slot, why, draft: !!kept } }));
    return s;
  };
  /** Ended while it was being saved: the answer still comes (`Late` in host.rs). */
  let late: number | null = null;
  const answer = (outcome: ArrangeOutcome) => {
    if (outcome.ok) {
      put({ prefs: { ...now().prefs, design: outcome.slot, scale: 1 } });
      return endArrange('saved');
    }
    phase('on');
    send({ kind: 'arrange-saved', data: outcome });
    return now();
  };
  const second = () => {
    const left = (page?.idleS ?? ARRANGE_IDLE_S) - ++quiet;
    if (left <= 0) return void endArrange('idle');
    if (left <= ARRANGE_WARN_S) send({ kind: 'arrange-idle', data: { left_s: left } });
  };

  const handlers: Handlers = {
    game_overlay_status: () => now(),
    game_overlay_set: ({ req }) => {
      const prefs = { ...now().prefs } as Record<string, unknown>;
      for (const [k, v] of Object.entries(req as GameOverlayPatch)) {
        if (!Object.hasOwn(CAN, k) || (v !== null && !CAN[k as keyof GameOverlayPrefs](v))) return fail('invalid', `${k} cannot have that value.`);
        prefs[k] = v ?? DEFAULTS[k as keyof GameOverlayPrefs];
      }
      const next = prefs as unknown as GameOverlayPrefs;
      if (next.design && next.design !== st?.prefs.design && !hasDesign(next.design)) return fail('not-found', 'There is no overlay in that place.');
      const missing = next.monitor_x === null || next.monitor_name !== st?.prefs.monitor_name ? false : (st?.monitor_missing ?? false);
      // A preview goes on, and a scene keeps its state while the switch and the overlay stay.
      const same = next.enabled === st?.prefs.enabled && !!next.design === !!st?.prefs.design;
      return put({ ...(same || st?.state === 'preview' ? { prefs: next } : idle(next)), monitor_missing: missing });
    },
    game_overlay_preview: () => {
      if (!now().prefs.design) return fail('invalid', 'Choose an overlay first.');
      if (now().arrange) return fail('invalid', 'Not while you arrange an overlay.');
      clearTimeout(timer);
      timer = setTimeout(tick, 1000);
      return put({ state: 'preview', reason: null, error: null, preview_left_s: GAME_OVERLAY_PREVIEW_S });
    },
    game_overlay_hide: ({ req }) => {
      if (st?.state === 'preview' && req.hidden) return put(idle(st.prefs));
      if (st?.state === 'shown' && req.hidden) return put({ state: 'waiting', reason: 'hidden' });
      if (st?.reason === 'hidden' && !req.hidden) return put({ state: 'shown', reason: null });
      return now();
    },
    game_overlay_retry: () => (st?.reason === 'page-failed' || st?.reason === 'error' ? put({ state: 'waiting', reason: 'opening', error: null }) : now()),
    game_overlay_rule: ({ req }) => {
      if (now().route !== 'kwin-rule') return fail('invalid', 'This desktop does not use the KWin rule.');
      put({ rule_installed: req.install });
      return put(idle(now().prefs));
    },
    game_overlay_ready: () => {
      if (!page) return fail('invalid', "Only the game overlay's own window says this.");
      const begin = () =>
        page.start().then((data) => {
          sessions = data.session;
          put({ state: 'arrange', reason: null, arrange: { session: data.session, slot: data.slot, phase: 'starting', idle_left_s: null } });
          // As the host's begin: the page lets go of the live overlay first.
          if (page.live) send({ kind: 'gone', data: {} });
          send({ kind: 'arrange', data });
        });
      if (!page.live) void begin();
      else {
        void page.live().then((l) => l.forEach(send));
        Object.assign(globalThis, { __arrangeNow: begin });
      }
      return null;
    },
    game_overlay_arrange: ({ req }) => {
      if (now().arrange) return fail('invalid', 'An overlay is being arranged already.');
      if (!hasDesign(req.slot)) return fail('not-found', 'There is no overlay in that place.');
      clearTimeout(timer);
      late = null;
      if (!req.resume) draft = null;
      timer = setTimeout(() => phase('on'), 400);
      return put({ state: 'arrange', reason: null, error: null, preview_left_s: null, arrange: { session: ++sessions, slot: req.slot, phase: 'starting', idle_left_s: null }, arrange_draft: null });
    },
    game_overlay_arrange_stop: () => endArrange('stopped'),
    game_overlay_arrange_saved: ({ req }) => {
      if (late === req.session) {
        late = null;
        if (!req.outcome.ok) return now();
        return put({ prefs: { ...now().prefs, design: req.outcome.slot, scale: 1 }, arrange_draft: null });
      }
      if (mine(req.session).phase !== 'saving') return fail('invalid', 'Nothing is being saved.');
      return answer(req.outcome);
    },
    game_overlay_arrange_beat: ({ req }) => {
      const a = mine(req.session);
      if (a.phase === 'starting') {
        phase('on');
        clearInterval(clock);
        if (page) clock = setInterval(second, 1000);
      }
      if (req.draft) draft = req.draft;
      if (req.active) {
        if ((page?.idleS ?? ARRANGE_IDLE_S) - quiet <= ARRANGE_WARN_S) send({ kind: 'arrange-idle', data: { left_s: null } });
        quiet = 0;
      }
      return null;
    },
    game_overlay_arrange_save: ({ req }) => {
      const a = mine(req.session);
      if (a.phase !== 'on') return fail('invalid', 'It is being saved already.');
      phase('saving');
      toMain.forEach((f) => f(structuredClone({ kind: 'save', data: { ...req, slot: a.slot } })));
      // No app beside this page: a forced save and a copy always go through.
      if (page) setTimeout(() => answer(page.answer && !req.force && !req.copy ? page.answer : { ok: true, slot: a.slot }), 300);
      return null;
    },
    game_overlay_arrange_end: ({ req }) => {
      mine(req.session);
      endArrange(req.why);
      return null;
    },
    game_overlay_fov: () => structuredClone(samples.game_overlay_fov ?? { vertical: null }),
  };
  return {
    handlers,
    onChange: (cb: (s: GameOverlayStatus) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
    onArrange: (cb: (m: GameOverlayArrangeMessage) => void) => {
      toMain.add(cb);
      return () => void toMain.delete(cb);
    },
    onPage: (cb: (m: GameOverlayMessage) => void) => {
      toPage.add(cb);
      return () => void toPage.delete(cb);
    },
  };
}
