/**
 * Settings backup in contract form (app/src-tauri/src/contract/settings_backup.rs): copies of the
 * game's settings, keybinds and characters, and putting one back. Re-exported by types.ts. The
 * words are in lib/settingsBackup.ts.
 *
 * Everything is refused while the plugin is off. A restore sends back the `stamp` of the
 * comparison the player was shown.
 */
import { call } from './client';
import type { Build, ChannelRef } from './types';

export type SettingsCopyReason = 'start' | 'exit' | 'app' | 'manual' | 'before_restore';
/** What putting one file back does. `replaced`: what changed in the file since is lost. */
export type SettingsChange = 'same' | 'replaced' | 'added';

export interface SettingsCopyRef {
  /** The channel whose list the copy is in. */
  channel: ChannelRef;
  set: string;
  copy: string;
}

export interface SettingsCopy {
  id: string;
  reason: SettingsCopyReason;
  /** When the files were last as in this copy. */
  time: string;
  /** When it was taken; earlier than `time` when later copies found nothing new. */
  taken_at: string;
  build: Build | null;
  files: number;
  bytes: number;
  /** Paths that are other than in the copy before it; empty for the oldest one. */
  changed: string[];
  /** Files left out: too large, or held open by the game. */
  left_out: number;
  /** The game wrote while the files were read. */
  while_writing: boolean;
  /** The channels whose files it holds. A copy taken before a restore names every channel that shares the `user/` folder: putting it back changes them all. */
  channels: string[];
}

export interface SettingsSet {
  key: string;
  /** More than one: these channels share one folder. */
  channels: string[];
  /** Newest first. */
  copies: SettingsCopy[];
}

export interface SettingsBackupList {
  channel: ChannelRef;
  game_running: boolean;
  sets: SettingsSet[];
  /** The install's other channels. */
  others: string[];
  keep_newest: number;
  keep_days: number;
  keep_before_restore_days: number;
}

export interface SettingsNewest {
  install: string;
  root: string;
  set: string;
  channels: string[];
  copies: number;
  time: string;
}

export interface SettingsBackupOverview {
  newest: SettingsNewest[];
  bytes: number;
  /** The folder picked for the second copy. */
  folder: string | null;
  folder_there: boolean;
}

export interface SettingsBackupMade {
  made: number;
  same: number;
  failed: number;
  left_out: number;
  folder_failed: boolean;
}

export interface SettingsFileLine {
  path: string;
  change: SettingsChange;
  bytes: number;
  /** When the file in place was last written. */
  now_time: string | null;
}

export interface SettingsComparison {
  from: SettingsCopyRef;
  copy: SettingsCopy;
  into: string;
  /** The other channels that use the same files. */
  also: string[];
  game_running: boolean;
  files: SettingsFileLine[];
  /** Files in place that the copy does not have: a restore leaves them. */
  extra: number;
  stamp: string;
}

export interface SettingsRestored {
  into: string;
  written: string[];
  same: number;
  /** The copy of the files from before, for "Undo". */
  before: SettingsCopyRef | null;
  /** What to know after it (a restored USER.cfg without the app's language line), or null. */
  note: string | null;
}

export interface SettingsJoystickCopy {
  from: SettingsCopyRef;
  taken_at: string;
  /** The controls file in it. */
  file: string;
}

export interface SettingsRestoreRequest {
  from: SettingsCopyRef;
  /** null: the channel the copy is listed under. */
  into: string | null;
  /** null: every file of the copy. */
  files: string[] | null;
  stamp: string;
}

type None = Record<string, never>;

export interface SettingsBackupCommandMap {
  settings_backup_overview: [None, SettingsBackupOverview];
  settings_backup_list: [{ req: { channel: ChannelRef } }, SettingsBackupList];
  settings_backup_now: [{ req: { channel: ChannelRef | null } }, SettingsBackupMade];
  settings_backup_compare: [{ req: { from: SettingsCopyRef; into: string | null } }, SettingsComparison];
  settings_backup_restore: [{ req: SettingsRestoreRequest }, SettingsRestored];
  settings_backup_delete: [{ req: SettingsCopyRef }, SettingsBackupList];
  settings_backup_open: [{ req: SettingsCopyRef }, null];
  settings_backup_pick_folder: [None, SettingsBackupOverview];
  settings_backup_forget_folder: [None, SettingsBackupOverview];
  settings_backup_joysticks: [{ req: { channel: ChannelRef } }, SettingsJoystickCopy | null];
}

/** Same order as `SETTINGS_BACKUP_COMMAND_NAMES` in contract/settings_backup.rs. */
export const SETTINGS_BACKUP_COMMANDS = [
  'settings_backup_overview',
  'settings_backup_list',
  'settings_backup_now',
  'settings_backup_compare',
  'settings_backup_restore',
  'settings_backup_delete',
  'settings_backup_open',
  'settings_backup_pick_folder',
  'settings_backup_forget_folder',
  'settings_backup_joysticks',
] as const satisfies readonly (keyof SettingsBackupCommandMap)[];

export const settingsBackupApi = {
  overview: () => call('settings_backup_overview', {}),
  list: (channel: ChannelRef) => call('settings_backup_list', { req: { channel } }),
  now: (channel: ChannelRef | null) => call('settings_backup_now', { req: { channel } }),
  compare: (from: SettingsCopyRef, into: string | null) => call('settings_backup_compare', { req: { from, into } }),
  restore: (req: SettingsRestoreRequest) => call('settings_backup_restore', { req }),
  remove: (copy: SettingsCopyRef) => call('settings_backup_delete', { req: copy }),
  open: (copy: SettingsCopyRef) => call('settings_backup_open', { req: copy }),
  pickFolder: () => call('settings_backup_pick_folder', {}),
  forgetFolder: () => call('settings_backup_forget_folder', {}),
  joysticks: (channel: ChannelRef) => call('settings_backup_joysticks', { req: { channel } }),
};
