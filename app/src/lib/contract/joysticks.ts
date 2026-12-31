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

/** The six ways a ship moves. */
export type JoystickMove = 'pitch' | 'yaw' | 'roll' | 'strafe_lateral' | 'strafe_vertical' | 'throttle';
/** A button's or a hat's way: nose down, left, down or back; or nose up, right, up or forward. */
export type JoystickWay = 'low' | 'high';

/** One control of a stick that moves the ship. */
export interface JoystickFlightInput {
  slot: number;
  /** The game's name of it: rotz, button9, hat1_left, rctrl+x. */
  input: string;
  /** null: both ways, as an axis does. */
  way: JoystickWay | null;
  inverted: boolean;
  /** Full input from this part of the axis's travel on, in percent; null: not set, or all of it. */
  saturation: number | null;
  /** The game's own default; the player did not set it. */
  game_default: boolean;
}

export interface JoystickFlightRow {
  move: JoystickMove;
  /** Empty: nothing on a stick. */
  inputs: JoystickFlightInput[];
}

export interface JoystickSlots {
  channel: ChannelRef;
  state: JoystickState;
  gap: JoystickGap | null;
  game_running: boolean;
  rows: JoystickSlotRow[];
  missing: { slot: number; stick: JoystickStick }[];
  /** What moves the ship: six rows, or none when the controls file does not say. */
  flight: JoystickFlightRow[];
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
