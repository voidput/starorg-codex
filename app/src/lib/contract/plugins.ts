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
}

export interface PluginList {
  api: string;
  /** Set when the compiled-in plugins did not pass the host's check: show it and no rows. */
  error: string | null;
  plugins: PluginInfo[];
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
}

export interface PluginAudit {
  entries: PluginAuditEntry[];
}

export interface PluginCommandMap {
  plugins_list: [Record<string, never>, PluginList];
  plugin_set_enabled: [{ req: PluginSetRequest }, PluginSetResult];
  plugin_retry: [{ req: { id: string } }, PluginList];
  plugins_audit: [Record<string, never>, PluginAudit];
  plugin_set_option: [{ req: { id: string; key: string; on: boolean; value?: string } }, PluginList];
}

/** Same order as `PLUGIN_COMMAND_NAMES` in contract/plugins.rs (a Rust test compares them). */
export const PLUGIN_COMMANDS = [
  'plugins_list',
  'plugin_set_enabled',
  'plugin_retry',
  'plugins_audit',
  'plugin_set_option',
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
};
