/**
 * The game overlay in the in-browser mock. No JSON import here, so node can load it.
 *
 * Off by default (the Rust sample `game_overlay_status`). `&gameoverlay=<scene>` starts in one of
 * the page's states, from the Rust samples (`scenes()` in tests_game_overlay.rs): off,
 * telemetry-off, no-design, library-missing, library-missing-kde, library-too-old, desktop-cannot,
 * needs-rule, rule, game-not-running, game-not-in-front, hidden, opening, nothing-to-show,
 * page-failed, error, shown, monitor-missing, preview. The buttons change it as in the app; the
 * browser has no game, so a switch turned on waits for one.
 */
import type { GameOverlayCommandMap, GameOverlayPatch, GameOverlayPrefs, GameOverlayStatus } from './gameOverlay';

type Handlers = { [K in keyof GameOverlayCommandMap]: (args: GameOverlayCommandMap[K][0]) => GameOverlayCommandMap[K][1] };

/** How long a preview shows (`PREVIEW_MS` in game_overlay/host.rs). */
export const GAME_OVERLAY_PREVIEW_S = 20;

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
  samples: { game_overlay_status?: GameOverlayStatus; game_overlay_scenes?: Record<string, GameOverlayStatus> },
  param: string | null,
  fail: (code: 'invalid' | 'not-found', message: string) => never,
  /** Whether an overlay is saved in this place; every place counts when the caller cannot say. */
  hasDesign: (slot: string) => boolean = () => true,
) {
  const scenes = samples.game_overlay_scenes;
  let st: GameOverlayStatus | undefined = structuredClone(scenes?.[param ?? ''] ?? samples.game_overlay_status);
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
    reason: !prefs.enabled ? 'off' : !prefs.design ? 'no-design' : st?.rule_installed === false ? 'needs-rule' : 'game-not-running',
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
    game_overlay_ready: () => fail('invalid', "Only the game overlay's own window says this."),
  };
  return {
    handlers,
    onChange: (cb: (s: GameOverlayStatus) => void) => {
      listeners.add(cb);
      return () => void listeners.delete(cb);
    },
  };
}
