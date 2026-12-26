/**
 * The game overlay in contract form (app/src-tauri/src/contract/game_overlay.rs;
 * docs/plans/specs/game-overlay.md): one of the player's overlay designs over the running game, in
 * a transparent window of its own. Off by default. Re-exported by types.ts.
 */
import { call } from './client';

/** Event name of [`GameOverlayStatus`], to every window on each change. */
export const GAME_OVERLAY_EVENT = 'game-overlay-status';

/** Event name of a [`GameOverlayMessage`], to the overlay's own window. */
export const GAME_OVERLAY_PAGE_EVENT = 'game-overlay-page';

/** `[game_overlay]` in config.toml. Scale 0.25 to 2, opacity 0.2 to 1. */
export interface GameOverlayPrefs {
  enabled: boolean;
  /** `overlay-1` to `overlay-8`; `null`: nothing shows. */
  design: string | null;
  /** The chosen monitor: name and origin in physical px. No origin: the primary one. */
  monitor_name: string | null;
  monitor_x: number | null;
  monitor_y: number | null;
  scale: number;
  opacity: number;
  /** `keep`: the design's own shape; `spread`: its parts go out to the monitor's edges. */
  fit: 'keep' | 'spread';
  anchor: 'top-left' | 'top' | 'top-right' | 'left' | 'center' | 'right' | 'bottom-left' | 'bottom' | 'bottom-right';
  crime_stat: boolean;
  /** Only while the game is in front, where the system can tell. */
  front_only: boolean;
}

export type GameOverlayState = 'off' | 'waiting' | 'shown' | 'preview';

/** Why nothing shows (`NotShown` in game_overlay/plan.rs). */
export type GameOverlayReason =
  | 'off'
  | 'telemetry-off'
  | 'no-design'
  | 'library-missing'
  | 'library-too-old'
  | 'desktop-cannot'
  | 'needs-rule'
  | 'page-failed'
  | 'error'
  | 'game-not-running'
  | 'hidden'
  | 'game-not-in-front'
  | 'opening'
  | 'nothing-to-show';

export interface GameOverlayStatus {
  prefs: GameOverlayPrefs;
  state: GameOverlayState;
  /** `null` while it shows. */
  reason: GameOverlayReason | null;
  /** How the window gets over the game; `null`: not asked yet, or not at all. */
  route: 'layer-shell' | 'kwin-rule' | 'plain' | null;
  can_front: boolean;
  /** KDE without the library only. */
  rule_installed: boolean | null;
  /** The chosen monitor is not there: the primary one is used. */
  monitor_missing: boolean;
  preview_left_s: number | null;
  /** The line to bind to a key, with this install's own path. */
  command: string;
  /** With reason `error`. */
  error: string | null;
}

/** Where the parts are in the overlay's window, in CSS px: one factor for both ways. */
export interface GameOverlayPlace {
  page: string;
  w: number;
  h: number;
  k: number;
  opacity: number;
  /** Upper left corner of each part, by part id. */
  parts: Record<string, [number, number]>;
}

/**
 * What the overlay's window is sent. `design`, `view`, `values`, `gone` and `alert` hold what the
 * same messages of the overlay design page's stream hold (lib/designer/designOverlay.ts).
 */
export type GameOverlayMessage =
  | { kind: 'hello'; data: { v: number; design: unknown } }
  | { kind: 'config' | 'view' | 'values' | 'gone' | 'alert'; data: unknown }
  | { kind: 'place'; data: GameOverlayPlace }
  | { kind: 'beat'; data: Record<string, never> };

/** `null` puts a setting back to its default. */
export type GameOverlayPatch = { [K in keyof GameOverlayPrefs]?: GameOverlayPrefs[K] | null };

export interface GameOverlayCommandMap {
  game_overlay_status: [Record<string, never>, GameOverlayStatus];
  game_overlay_set: [{ req: GameOverlayPatch }, GameOverlayStatus];
  game_overlay_preview: [Record<string, never>, GameOverlayStatus];
  game_overlay_hide: [{ req: { hidden: boolean } }, GameOverlayStatus];
  game_overlay_retry: [Record<string, never>, GameOverlayStatus];
  game_overlay_rule: [{ req: { install: boolean } }, GameOverlayStatus];
  /** The overlay's own window only: its page listens. */
  game_overlay_ready: [Record<string, never>, null];
}

/** Same order as `GAME_OVERLAY_COMMAND_NAMES` in contract/game_overlay.rs. */
export const GAME_OVERLAY_COMMANDS = [
  'game_overlay_status',
  'game_overlay_set',
  'game_overlay_preview',
  'game_overlay_hide',
  'game_overlay_retry',
  'game_overlay_rule',
  'game_overlay_ready',
] as const satisfies readonly (keyof GameOverlayCommandMap)[];

export const gameOverlayApi = {
  status: () => call('game_overlay_status', {}),
  /** Change the given settings; the others stay. */
  set: (req: GameOverlayPatch) => call('game_overlay_set', { req }),
  /** 20 s with made-up values, with or without the game and the switch. */
  preview: () => call('game_overlay_preview', {}),
  /** Hide now, or show again. Does nothing while the game does not run. */
  hide: (hidden: boolean) => call('game_overlay_hide', { req: { hidden } }),
  /** Try again after the page stopped three times or the window could not open. */
  retry: () => call('game_overlay_retry', {}),
  /** KDE without the library: add or remove our KWin rule, from the player's own button. */
  rule: (install: boolean) => call('game_overlay_rule', { req: { install } }),
  /** The overlay's own window: its page listens. */
  ready: () => call('game_overlay_ready', {}),
};
