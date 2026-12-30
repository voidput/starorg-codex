/**
 * The game overlay in contract form (app/src-tauri/src/contract/game_overlay.rs;
 * docs/plans/specs/game-overlay.md): one of the player's overlay designs over the running game, in
 * a transparent window of its own. Off by default. Re-exported by types.ts.
 */
import { call } from './client';
import type { ChannelRef } from './types';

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

export type GameOverlayState = 'off' | 'waiting' | 'shown' | 'preview' | 'arrange';

/** Why nothing shows (`NotShown` in game_overlay/plan.rs). */
export type GameOverlayReason =
  | 'off'
  | 'telemetry-off'
  | 'no-design'
  | 'library-missing'
  | 'library-too-old'
  | 'desktop-cannot'
  | 'page-failed'
  | 'error'
  | 'game-not-running'
  | 'hidden'
  | 'game-not-in-front'
  | 'opening'
  | 'nothing-to-show'
  | 'stopped';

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
  arrange: GameOverlayArrange | null;
  arrange_draft: string | null;
}

export type ArrangeEnd = 'saved' | 'cancel' | 'esc' | 'editor' | 'stopped' | 'flag' | 'switch-off' | 'settings' | 'monitor-gone' | 'design-gone' | 'idle' | 'page-quiet' | 'page-ended' | 'window-gone' | 'error';
/** In `GameOverlayStatus`: `arrange: GameOverlayArrange | null; arrange_draft: string | null` (the place whose arrangement is kept). */
export interface GameOverlayArrange { session: number; slot: string; phase: 'starting' | 'on' | 'saving'; idle_left_s: number | null }
/** What the window draws and adds from. Built and read in TypeScript only; Rust passes it on. */
/**
 * `needs` of a row: what it needs before it is offered (lib/designer/partConditions.ts); absent:
 * nothing. `facts`: whether each need was met when it started; absent: every need is met.
 * `cockpit`: the ship whose cockpit guides are drawn (lib/designer/cockpitZones.ts) and the field of
 * view for them (vertical degrees; null: not known); absent: none.
 */
export interface ArrangeKit { v: 1; design: unknown; panels: Record<string, unknown>; looks: Record<string, unknown>; catalogue: { ref: string | null; name: string; from: string; cells: [number, number]; needs?: string[] }[]; in_obs: 'on' | 'off' | null; facts?: { relay_plugin: boolean; relay_room: boolean; navigation: boolean }; cockpit?: { ship: string; fov: number | null } }
export type ArrangeOutcome = { ok: true; slot: string } | { ok: false; why: 'conflict' | 'full' | 'error'; message: string };
/** `arrange` to the window. Logical px of the monitor, counted from its corner. */
export interface ArrangeStart { session: number; slot: string; monitor: { name: string | null; w: number; h: number }; k: number; page: string; rects: Record<string, Record<string, [number, number, number, number]>>; keys: boolean; idle_s: number; kit: ArrangeKit; draft: unknown | null }
export const GAME_OVERLAY_ARRANGE_EVENT = 'game-overlay-arrange';
export type GameOverlayArrangeMessage =
  | { kind: 'save'; data: { session: number; slot: string; design: unknown; copy: boolean; force: boolean; open: boolean } }
  | { kind: 'ended'; data: { slot: string; why: ArrangeEnd; draft: boolean } };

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
  | { kind: 'beat'; data: Record<string, never> }
  | { kind: 'arrange'; data: ArrangeStart }
  | { kind: 'arrange-idle'; data: { left_s: number | null } }
  | { kind: 'arrange-saved'; data: { ok: false; why: 'conflict' | 'full' | 'error' | 'no-answer'; message: string } }
  | { kind: 'arrange-end'; data: { why: ArrangeEnd } };

/** The field of view the game saved: degrees from the top of the view to its bottom, 20 to 150; null: its file says none. */
export interface GameFov {
  vertical: number | null;
}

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
  game_overlay_arrange: [{ req: { slot: string; kit: ArrangeKit; resume: boolean } }, GameOverlayStatus];
  game_overlay_arrange_stop: [Record<string, never>, GameOverlayStatus];
  game_overlay_arrange_saved: [{ req: { session: number; outcome: ArrangeOutcome } }, GameOverlayStatus];
  game_overlay_arrange_beat: [{ req: { session: number; active: boolean; draft: unknown | null } }, null];
  game_overlay_arrange_save: [{ req: { session: number; design: unknown; copy: boolean; force: boolean; open: boolean } }, null];
  game_overlay_arrange_end: [{ req: { session: number; why: 'cancel' | 'esc' | 'editor' } }, null];
  game_overlay_fov: [{ req: { channel: ChannelRef } }, GameFov];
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
  'game_overlay_arrange',
  'game_overlay_arrange_stop',
  'game_overlay_arrange_saved',
  'game_overlay_arrange_beat',
  'game_overlay_arrange_save',
  'game_overlay_arrange_end',
  'game_overlay_fov',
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
  /** Arrange on screen, from the player's own button in the main window. */
  arrange: (slot: string, kit: ArrangeKit, resume: boolean) => call('game_overlay_arrange', { req: { slot, kit, resume } }),
  arrangeStop: () => call('game_overlay_arrange_stop', {}),
  /** The main window's answer to `save`. */
  arrangeSaved: (session: number, outcome: ArrangeOutcome) => call('game_overlay_arrange_saved', { req: { session, outcome } }),
  /** The overlay's own window, each second while arranging. `draft`: only when it changed. */
  arrangeBeat: (session: number, active: boolean, draft: unknown | null) => call('game_overlay_arrange_beat', { req: { session, active, draft } }),
  arrangeSave: (session: number, design: unknown, copy: boolean, force: boolean, open = false) => call('game_overlay_arrange_save', { req: { session, design, copy, force, open } }),
  arrangeEnd: (session: number, why: 'cancel' | 'esc' | 'editor') => call('game_overlay_arrange_end', { req: { session, why } }),
  /** For the editor's cockpit guides: this number of the game's settings file, and nothing else of it. */
  fov: (channel: ChannelRef) => call('game_overlay_fov', { req: { channel } }),
};
