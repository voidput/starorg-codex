/**
 * Joystick slots in contract form (app/src-tauri/src/contract/joysticks.rs): which stick is in
 * which slot, against the order the user saved as good. Re-exported by types.ts. The words are
 * in lib/joysticks.ts.
 *
 * Two commands: read, and save the order shown. Neither writes to the game folder, and nothing
 * here sends a console line: the user copies it.
 */
import { call } from './client';
import type { ChannelRef } from './types';

/** The one answer of the page. */
export type JoystickState = 'not_enough_data' | 'no_saved_order' | 'matches' | 'binds_moved' | 'moved' | 'followed' | 'missing' | 'duplicate' | 'new_stick';
/** `not_enough_data`: what is missing. */
export type JoystickGap = 'no_controls_file' | 'controls_unreadable' | 'controls_profiles' | 'no_session' | 'no_sticks' | 'log_older';
/** `moved`: why there are no console lines. */
export type JoystickBlock = 'twins' | 'game_not_running' | 'controls_older' | 'sources_disagree' | 'too_few_binds' | 'binds_unclear';
export type JoystickRowState = 'unchecked' | 'same' | 'moved' | 'new' | 'duplicate' | 'twin' | 'missing' | 'empty' | 'binds_only';

export interface JoystickStick {
  name: string;
  /** The product id the game shows in braces; empty when it gave none. */
  guid: string;
}

/** One slot (js1, js2, ...). */
export interface JoystickSlotRow {
  slot: number;
  now: JoystickStick | null;
  saved: JoystickStick | null;
  /** Where `now` was saved (`moved` only). */
  was: number | null;
  /** null: the controls file does not say. */
  binds: number | null;
  state: JoystickRowState;
}

export interface JoystickSlots {
  channel: ChannelRef;
  state: JoystickState;
  gap: JoystickGap | null;
  game_running: boolean;
  rows: JoystickSlotRow[];
  missing: { slot: number; stick: JoystickStick }[];
  /** Console lines, in the order to type them. Only with `moved` and no `blocks`. */
  commands: string[];
  blocks: JoystickBlock[];
  /** Both files name the same sticks for the same slots; null: one of them says nothing. */
  agree: boolean | null;
  can_save: boolean;
  /** Send it back with a save: the save is for exactly the order shown. */
  stamp: string;
  saved_at: string | null;
  /** The saved order is there and cannot be read. */
  saved_unreadable: boolean;
  /** The game's last start, from Game.log. */
  session_at: string | null;
  /** When the game last wrote its controls file. */
  controls_at: string | null;
}

export interface JoystickCommandMap {
  joystick_slots: [{ req: { channel: ChannelRef } }, JoystickSlots];
  joystick_slots_save: [{ req: { channel: ChannelRef; stamp: string } }, JoystickSlots];
}

/** Same order as `JOYSTICK_COMMAND_NAMES` in contract/joysticks.rs. */
export const JOYSTICK_COMMANDS = ['joystick_slots', 'joystick_slots_save'] as const satisfies readonly (keyof JoystickCommandMap)[];

export const joysticksApi = {
  read: (channel: ChannelRef) => call('joystick_slots', { req: { channel } }),
  save: (channel: ChannelRef, stamp: string) => call('joystick_slots_save', { req: { channel, stamp } }),
};
