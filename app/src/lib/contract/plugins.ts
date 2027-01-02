/**
 * The Plugins list in contract form (app/src-tauri/src/contract/plugins.rs;
 * docs/plans/specs/v2-plugin-host.md, section 9): one row per plugin the app runs, its switch,
 * and the audit list. Re-exported by types.ts.
 *
 * The host computes every state; the switches stay where they were in 1.x, so a row and the
 * plugin's own Settings section never disagree.
 */
import { call } from './client';

/** Event name of [`PluginList`]: the whole list after every host pass that changed something. */
export const PLUGINS_EVENT = 'plugins';

export interface PluginRef {
  id: string;
  name: string;
}

export interface PluginReason {
  /** Stable, snake_case: `pick_channel`, `port_in_use`. */
  code: string;
  /** Shown as is. */
  text: string;
  /** The Settings anchor where the user fixes it. */
  fix: string | null;
}

export type PluginProviderState = 'off' | 'waiting' | 'failed' | 'unavailable';

export type PluginWaitCause =
  | { kind: 'provider'; id: string; name: string; state: PluginProviderState; reason: PluginReason | null }
  | { kind: 'own'; reason: PluginReason };

/** Whose plugin it is: `first`, StarOrg's own (the game's files, this PC, StarOrg's services); `third`, a service or hardware maker StarOrg does not run, and every plugin that is not built in. */
export type PluginParty = 'first' | 'third';

export type PluginUnavailable = 'not_in_this_build' | 'store_build' | 'platform' | 'provider';

export type PluginStateInfo =
  | { state: 'off' }
  | { state: 'waiting'; cause: PluginWaitCause }
  | { state: 'running' }
  | { state: 'failed'; text: string }
  | { state: 'unavailable'; why: PluginUnavailable; provider: PluginRef | null };

export interface PluginGrant {
  /** `signals`, `net`, `storage`, `frames`, `trusted`, ... */
  capability: string;
  /** The pattern, family, frame class or trusted name; empty for a yes/no capability. */
  scope: string;
  /** `implicit` (a built-in's switch) or `user`. */
  origin: string;
  in_use: boolean;
}

export interface PluginInfo {
  id: string;
  /** The app's own, or the maker's for a private plugin: plain text, with the label of its maker beside it. */
  name: string;
  description: string;
  version: string;
  kinds: string[];
  experimental: boolean;
  /** The switch is never saved: off again at every start of the app. */
  session_only: boolean;
  /** "Built-in" for every row in 2.0. */
  tier: string;
  /** The list's group. Older samples have none: read it through `partyOf` (lib/plugins.ts). */
  party?: PluginParty;
  /** The switch, whatever the state. */
  enabled: boolean;
  state: PluginStateInfo;
  /** Only while running. */
  activity: string | null;
  requires: PluginRef[];
  optional: PluginRef[];
  used_by: PluginRef[];
  /** Holder names (plugin ids, `host:bindings`); providers only. */
  held_by: string[];
  grants: PluginGrant[];
  /** The Settings anchor of the plugin's own section. */
  setup: string | null;
  /** Providers: the last sentence of the pause confirm. */
  note: string | null;
  /** Its options (extra switches under the main one), in key order. */
  options: PluginOption[];
  /** A sandboxed plugin's package. No shipped build has one. */
  package?: PluginPackage;
}

export interface PluginList {
  api: string;
  /** Set when the compiled-in plugins did not pass the host's check: show it and no rows. */
  error: string | null;
  plugins: PluginInfo[];
  /** Only in a build with sandboxed plugins. */
  packages?: PluginPackagesInfo;
}

export interface PluginSetRequest {
  id: string;
  enabled: boolean;
  confirm?: boolean;
}

export type PluginSetOutcome = 'done' | 'needs_confirm' | 'needs_setup' | 'refused';

export interface PluginSetResult {
  outcome: PluginSetOutcome;
  pauses: PluginRef[];
  setup: string | null;
  message: string | null;
  list: PluginList;
}

export interface PluginAuditEntry {
  at: string;
  plugin: string;
  kind: string;
  what: string;
  count: number;
}

/** One of a plugin's options: an extra switch, or a choice of a few values, on its Settings page, kept by the app. */
export interface PluginOption {
  key: string;
  label: string;
  help: string | null;
  /** A switch's value; false for a choice. */
  on: boolean;
  /** A choice's values, in order; absent for a switch. */
  choices?: string[];
  /** A choice's value; absent for a switch. */
  value?: string;
  /** The words are a private plugin's, not the app's: said beside it. */
  own?: boolean;
}

export interface PluginAudit {
  entries: PluginAuditEntry[];
}

// --- Sandboxed plugins (app/src-tauri/src/contract/plugin_packages.rs) ----------------------
//
// Nothing sent from here is a yes: what needs one is asked by a system dialog the backend opens
// inside the command, and a "no" there fails with the code `cancelled`. No command takes a path.

/** `private`: signed with a key the user added on this PC. */
export type PluginPackageOrigin = 'index' | 'file' | 'private';

/** What a plugin may read of Game.log. */
export type PluginLogPick = 'off' | 'events' | 'redacted' | 'raw';

/** `unreadable`: it cannot be opened; offer "Start with an empty database", as for a damaged one. */
export type PluginDataState = 'ok' | 'new' | 'newer' | 'damaged' | 'unreadable';

/** The answer an uninstall needs; there is no default. */
export type PluginSavedAnswer = 'keep' | 'delete';

export interface PluginLogLevel {
  now: PluginLogPick;
  /** The highest level that can be picked. */
  asked: PluginLogPick;
}

/** A plugin's database, in bytes. `limit` and `asked` are 0 when the installed version asks for none and an earlier one left it: show its size and "Delete data". */
export interface PluginData {
  used: number;
  /** The user's. */
  limit: number;
  /** What the plugin would like at most. */
  asked: number;
  state: PluginDataState;
}

export interface PluginContentCounts {
  looks: number;
  panels: number;
  mfds: number;
  /** Overlay templates. */
  overlays: number;
}

export interface PluginInstalled {
  version: string;
  /** Of the package file, 64 hex digits. */
  sha256: string;
  key_id: string;
  origin: PluginPackageOrigin;
  /** The official list has this copy, or had it. False: show "Not published" for good. */
  listed: boolean;
  /** UTC, seconds. */
  installed_at: string;
  /** The version the official list offers instead. */
  update: string | null;
  /** The official list was read and does not name this plugin. */
  not_offered: boolean;
  /** The official list has withdrawn this version: warn. It goes on running. */
  yanked: boolean;
  /** The grants that are given and on. */
  grants: string[];
  /** Null: it asked for no log. */
  log: PluginLogLevel | null;
  /** Bytes, when it asks for more than every plugin gets. */
  memory: number | null;
  content: PluginContentCounts;
  /** Null: it has no database. */
  data: PluginData | null;
  /** Everything it has saved on this PC, in bytes: the size in the uninstall's question. */
  saved_bytes: number;
}

/** How far the browser sign-in is that the user last began with Connect. `waiting`: for the browser, or for what the plugin makes of it. `refused`: the site said no. `failed`: it took too long, the browser did not open, or it could not be kept. */
export type PluginSignInPhase = 'none' | 'waiting' | 'refused' | 'failed';

export interface PluginPackage {
  /** `ready`, `not_installed`, `blocked_by_starorg`, `list_too_old`, `stop_list_unreadable`, `stop_list_newer`, `held_not_listed`, `not_the_published`, `withdrawn`, `older_than_published`, `needs_newer_app`, `below_minimum`, `key_not_known`, `changing`, `installed_list_unreadable`, `installed_list_not_opened`. A private plugin also: `needs_keyring`, `private_keys_unreadable`, `private_keys_not_opened`, `private_key_gone`, `not_the_installed`. */
  state: string;
  /** Shown as is; empty when ready. */
  text: string;
  /** Bytes sent to its named hosts today (UTC). */
  sent_today: number;
  sent_per_day: number;
  /** A browser sign-in is kept for it in the system's password store: `plugin_sign_out` deletes it, whatever state the plugin is in. */
  signed_in: boolean;
  /** A new list comes when it changes, except that `waiting` turns into `failed` by itself when a step takes over 150 seconds. */
  sign_in_phase: PluginSignInPhase;
  /** The user has yet to enter the address of its server: it cannot sign in before. The address itself is only in `private_keys`. */
  needs_address: boolean;
  installed: PluginInstalled | null;
}

export interface PluginPackagesInfo {
  /** This build installs a plugin from a file. */
  from_file: boolean;
  /** The list of installed plugins does not read: none runs, and `plugins_remove_all` is offered. Not for one that cannot be opened. */
  list_unreadable: boolean;
  /** The stop list on this PC is damaged: none runs, and `plugins_repair_stop_list` is offered. */
  stop_list_damaged: boolean;
}

export interface PluginReviewLine {
  /** `net`, `storage`, `log`, `data`, ... */
  kind: string;
  text: string;
  /** The installed version does not have it. */
  more: boolean;
}

export interface PluginReviewContent {
  /** `looks`, `panels`, `mfds`, `overlays`. */
  kind: string;
  name: string;
  /** `new`, `changed`, `same`, `gone`. */
  change: string;
  /** The JSON text of a new or changed widget, layout or overlay template: list its buttons with their real actions (the designer's importer reads it). */
  document: string | null;
}

export interface PluginReviewLevel {
  pick: PluginLogPick;
  /** Null for off. */
  text: string | null;
  louder: string | null;
}

/** What would be installed. One waits at a time, for five minutes; it can be answered once. */
export interface PluginReview {
  ticket: number;
  id: string;
  name: string;
  version: string;
  sha256: string;
  key_id: string;
  origin: PluginPackageOrigin;
  /** `published`, `not_published`, `not_checked`, `private`. */
  standing: string;
  standing_text: string;
  /** The version it replaces: an update. */
  previous: string | null;
  replaces_unpublished: boolean;
  lines: PluginReviewLine[];
  /** Kinds of grant the new version no longer asks for. */
  dropped: string[];
  content: PluginReviewContent[];
  /** Not empty: `plugin_install` needs one of these as `log`. */
  levels: PluginReviewLevel[];
  /** The boxed line above all others. */
  louder: string | null;
  /** Exactly with the standing `private`; `standing_text` is then a boxed line too. */
  private?: PrivateReviewInfo;
}

export interface PluginReviewOption {
  label: string;
  help: string | null;
  /** `new`, `changed` (its words), `same`, `gone`. */
  change: string;
}

/** What a review says of a private plugin beside its rows. The `id` of the review is the row's, its `name` what the plugin is called once it is installed. */
export interface PrivateReviewInfo {
  /** The id inside the package. */
  own_id: string;
  /** The name of the key on the user's list; for a new maker the plugin's own id. */
  label: string;
  /** The fingerprint of its maker's key, when the key came with the file and is not on this PC's list: installing it puts the key there. */
  new_maker?: string;
  /** With `new_maker`: this key was on the list before and was taken off it. */
  removed_before?: boolean;
  /** What the installed version is called, when the update gives it another name. */
  previous_name?: string;
  /** Its own switches, in its maker's words; new and changed ones are off after the install. */
  options?: PluginReviewOption[];
  /** It replaces another file with the same version. */
  same_version: boolean;
}

/** `unreadable`: changed by something else, or damaged; `private_keys_start_anew` is offered. */
export type PrivateKeysState = 'ok' | 'unreadable' | 'not_opened' | 'no_keyring';

export interface PrivateKeyInfo {
  key_id: string;
  label: string;
  /** UTC, seconds. */
  added_at: string;
}

/** A private plugin that is installed, or was. */
export interface PrivatePluginInfo {
  /** The id of its row in `plugins_list`; empty when it has none any more. */
  slot: string;
  /** The id inside its package. */
  own_id: string;
  key_id: string;
  installed: boolean;
  /** The host name of the server the user entered for it, if it asks for one. */
  address: string | null;
}

/** `private_keys`: the one answer, beside a review, that names the user's keys and the ids of what they signed. For the main window only. */
export interface PrivateKeys {
  state: PrivateKeysState;
  /** Shown as is; empty when `state` is `ok`. */
  text: string;
  /** With `unreadable`: nothing says any more which private plugin some saved data is from, so no plugin gets that back after `private_keys_start_anew`. */
  nobodys_data: boolean;
  max_keys: number;
  keys: PrivateKeyInfo[];
  plugins: PrivatePluginInfo[];
}

export interface PluginInstallRequest {
  ticket: number;
  log?: PluginLogPick;
}

export interface PluginKeptItem {
  id: string;
  bytes: number;
}

/** "Data of removed plugins". */
export interface PluginKeptData {
  items: PluginKeptItem[];
}

/** What one live value of a plugin is: the kinds and units of the signal catalogue, without alerts, pulses, times and ratio lists. */
export type PluginValueKind =
  | { t: 'bool' }
  | { t: 'number'; unit: string; min: number; max: number }
  | { t: 'count' }
  | { t: 'state'; keys: string[] }
  | { t: 'text'; max_chars: number };

export interface PluginValueDef {
  /** The value's id is `plugin.<slug>.<name>`. */
  name: string;
  kind: PluginValueKind;
}

/** `plugin_values`: a plugin of this app that can have live values of its own (docs/plans/specs/plugin-sandbox.md 22.11). */
export interface PluginValueSource {
  id: string;
  slug: string;
  /** The app's own name for it, never the package's. */
  name: string;
  /** Its package is there and whole. */
  installed: boolean;
  /** What the package declares; empty while it is not installed. */
  values: PluginValueDef[];
}

export interface PluginCommandMap {
  plugins_list: [Record<string, never>, PluginList];
  plugin_set_enabled: [{ req: PluginSetRequest }, PluginSetResult];
  plugin_retry: [{ req: { id: string } }, PluginList];
  plugins_audit: [Record<string, never>, PluginAudit];
  plugin_set_option: [{ req: { id: string; key: string; on: boolean; value?: string } }, PluginList];
  plugin_review_index: [{ req: { id: string } }, PluginReview];
  plugin_review_file: [Record<string, never>, PluginReview | null];
  plugin_review_cancel: [{ req: { ticket: number } }, null];
  plugin_install: [{ req: PluginInstallRequest }, PluginList];
  plugin_set_log: [{ req: { id: string; log: PluginLogPick } }, PluginList];
  plugin_set_data_limit: [{ req: { id: string; bytes: number } }, PluginList];
  plugin_set_address: [{ req: { id: string; address: string | null } }, PluginList];
  plugin_delete_data: [{ req: { id: string } }, PluginList];
  plugin_start_empty: [{ req: { id: string } }, PluginList];
  plugin_sign_in: [{ req: { id: string } }, PluginList];
  plugin_sign_out: [{ req: { id: string } }, PluginList];
  plugin_uninstall: [{ req: { id: string; saved: PluginSavedAnswer } }, PluginList];
  plugins_remove_all: [Record<string, never>, PluginList];
  plugins_repair_stop_list: [Record<string, never>, PluginList];
  plugins_kept_data: [Record<string, never>, PluginKeptData];
  plugin_delete_kept: [{ req: { id: string } }, PluginKeptData];
  plugin_values: [Record<string, never>, PluginValueSource[]];
  private_keys: [Record<string, never>, PrivateKeys];
  private_keys_retry: [Record<string, never>, PluginList];
  private_key_add: [{ req: { key: string; label: string } }, PluginList];
  private_key_remove: [{ req: { key_id: string; saved: PluginSavedAnswer } }, PluginList];
  private_keys_start_anew: [{ req: { saved: PluginSavedAnswer } }, PluginList];
}

/** Same order as `PLUGIN_COMMAND_NAMES` in contract/plugins.rs (a Rust test compares them). */
export const PLUGIN_COMMANDS = [
  'plugins_list',
  'plugin_set_enabled',
  'plugin_retry',
  'plugins_audit',
  'plugin_set_option',
  'plugin_review_index',
  'plugin_review_file',
  'plugin_review_cancel',
  'plugin_install',
  'plugin_set_log',
  'plugin_set_data_limit',
  'plugin_set_address',
  'plugin_delete_data',
  'plugin_start_empty',
  'plugin_sign_in',
  'plugin_sign_out',
  'plugin_uninstall',
  'plugins_remove_all',
  'plugins_repair_stop_list',
  'plugins_kept_data',
  'plugin_delete_kept',
  'plugin_values',
  'private_keys',
  'private_keys_retry',
  'private_key_add',
  'private_key_remove',
  'private_keys_start_anew',
] as const satisfies readonly (keyof PluginCommandMap)[];

const none = {} as Record<string, never>;

export const pluginsApi = {
  list: () => call('plugins_list', none),
  setEnabled: (id: string, enabled: boolean, confirm = false) => call('plugin_set_enabled', { req: { id, enabled, confirm } }),
  retry: (id: string) => call('plugin_retry', { req: { id } }),
  audit: () => call('plugins_audit', none),
  setOption: (id: string, key: string, on: boolean) => call('plugin_set_option', { req: { id, key, on } }),
  /** A choice: one of the option's `choices`. */
  setChoice: (id: string, key: string, value: string) => call('plugin_set_option', { req: { id, key, on: false, value } }),
  /** The newest version on the official list: an install or an update. */
  reviewIndex: (id: string) => call('plugin_review_index', { req: { id } }),
  /** Opens the system's file dialog; null: nothing was picked. */
  reviewFile: () => call('plugin_review_file', none),
  cancelReview: (ticket: number) => call('plugin_review_cancel', { req: { ticket } }),
  /** `log`: exactly when the review offers levels. */
  install: (ticket: number, log?: PluginLogPick) => call('plugin_install', { req: { ticket, log } }),
  setLog: (id: string, log: PluginLogPick) => call('plugin_set_log', { req: { id, log } }),
  setDataLimit: (id: string, bytes: number) => call('plugin_set_data_limit', { req: { id, bytes } }),
  /** The server of a private plugin that asks for one (`user_server`): a link or a host name as the user typed it; null takes it away. Another address deletes the sign-in and restarts the plugin. */
  setAddress: (id: string, address: string | null) => call('plugin_set_address', { req: { id, address } }),
  deleteData: (id: string) => call('plugin_delete_data', { req: { id } }),
  startEmpty: (id: string) => call('plugin_start_empty', { req: { id } }),
  /** The user's press on Connect, and nothing else: the running plugin may open the browser once. `signed_in` changes when it is done. */
  signIn: (id: string) => call('plugin_sign_in', { req: { id } }),
  /** Disconnect: deletes the kept sign-in, also of a plugin that is off, blocked or failed. */
  signOut: (id: string) => call('plugin_sign_out', { req: { id } }),
  uninstall: (id: string, saved: PluginSavedAnswer) => call('plugin_uninstall', { req: { id, saved } }),
  removeAll: () => call('plugins_remove_all', none),
  /** Only while `stop_list_damaged`: asks in a system dialog, then reads a fresh official list. */
  repairStopList: () => call('plugins_repair_stop_list', none),
  keptData: () => call('plugins_kept_data', none),
  deleteKept: (id: string) => call('plugin_delete_kept', { req: { id } }),
  /** Whose live values there can be; empty in a build without sandboxed plugins. */
  values: () => call('plugin_values', none),
  /** The user's own signing keys and what they signed. */
  privateKeys: () => call('private_keys', none),
  /** "Try again" while the list of keys is `no_keyring` or `not_opened`: the password store is asked once more, and may ask the user to unlock it. */
  retryPrivateKeys: () => call('private_keys_retry', none),
  /** `key`: the text of a minisign `.pub` file, or its key line. Asks in a system dialog; only with Developer tools on. */
  addPrivateKey: (key: string, label: string) => call('private_key_add', { req: { key, label } }),
  /** Asks in a system dialog, then uninstalls what the key signed. */
  removePrivateKey: (key_id: string, saved: PluginSavedAnswer) => call('private_key_remove', { req: { key_id, saved } }),
  /** Only while the list of keys is `unreadable`: asks in a system dialog. */
  startPrivateKeysAnew: (saved: PluginSavedAnswer) => call('private_keys_start_anew', { req: { saved } }),
};
