/**
 * The app's global keys in contract form (app/src-tauri/src/contract/hotkeys.rs;
 * docs/plans/specs/hotkeys.md). Re-exported by types.ts. The key names are in lib/hotkeys.ts.
 *
 * Off by default. A key runs one of three actions of the app itself; none presses anything in the game.
 */
import { call } from './client';

export type HotkeyAction = 'overlay-toggle' | 'overlay-build' | 'overlay-editor';
/** `direct`: the app asks the system for each key. `portal`: the desktop holds them (Wayland). */
export type HotkeyRoute = 'direct' | 'portal';
export type HotkeysState = 'off' | 'starting' | 'on' | 'failed';

export interface HotkeyRow {
  action: HotkeyAction;
  /** The player's key or the default; null: none. With `portal` only what the app suggests. */
  key: string | null;
  default: string;
  /** `portal`, while on: the key as the desktop names it. */
  shown: string | null;
  error: string | null;
}

export interface HotkeysStatus {
  enabled: boolean;
  /** null: this system gives no global keys. */
  route: HotkeyRoute | null;
  state: HotkeysState;
  error: string | null;
  /** `configure` opens a window of the desktop. */
  can_configure: boolean;
  rows: HotkeyRow[];
}

/** What is absent stays. A key: null the default, '' none. */
export interface HotkeysChange {
  enabled?: boolean;
  keys?: Partial<Record<HotkeyAction, string | null>>;
}

export interface HotkeyCommandMap {
  hotkeys_status: [Record<string, never>, HotkeysStatus];
  hotkeys_set: [{ req: HotkeysChange }, HotkeysStatus];
  hotkeys_configure: [Record<string, never>, HotkeysStatus];
}

/** Event names (client.ts writes them out: this module imports it). */
export const HOTKEYS_EVENT = 'hotkeys-status';
export const HOTKEY_EVENT = 'hotkey';

export const hotkeysApi = {
  status: () => call('hotkeys_status', {}),
  set: (req: HotkeysChange) => call('hotkeys_set', { req }),
  configure: () => call('hotkeys_configure', {}),
};
