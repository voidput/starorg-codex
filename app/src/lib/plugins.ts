/**
 * Words for the Plugins list (docs/plans/specs/v2-plugin-host.md, section 10): the state chip
 * and the line under it, the two confirms, and what a plugin may do in plain words. Every
 * string of the card sits here, so a rename (the spec's Open 1) is one file. Pure: no store,
 * no DOM, so node tests read it.
 */
import type { PluginGrant, PluginInfo, PluginList, PluginParty, PluginRef } from './contract/plugins';
import type { StatusTone } from './format';

/** The telemetry relay's plugin id: its row has its own controls (RelayPluginRow.svelte). No row in a build without it. */
export const RELAY_PLUGIN = 'tools.starorg.relay';

/** The local MCP server's plugin id: its page holds the connection details (McpPluginRow.svelte). */
export const MCP_PLUGIN = 'tools.starorg.mcp';

/** The MCP server's own settings: their anchor (`MCP_SETUP` in plugins/mod.rs). */
export const MCP_ROW = 'mcp-server';

/**
 * The Options section's line while it is closed: how many of a plugin's options are on. Empty
 * (no line) when it has no switches, only choices.
 */
export function optionsSummary(all: readonly { on: boolean; choices?: readonly string[] }[]): string {
  // The switches only: a choice is neither on nor off.
  const options = all.filter((o) => !o.choices?.length);
  if (options.length === 0) return '';
  const n = options.filter((o) => o.on).length;
  return n === 0 ? 'All off' : n === options.length ? (n === 1 ? 'On' : 'All on') : `${n} of ${options.length} on`;
}

/**
 * Developer tools' plugin id: Explorer, Datasets, Diff and Files, and the developer-only
 * settings. Its switch is Developer mode's (`settings.advanced.developer_mode`).
 */
export const DEVTOOLS_PLUGIN = 'tools.starorg.devtools';
/** Its options (plugins/devtools/plugin.toml): the export buttons show only while one is on. */
export const MODEL_EXPORTS = 'model_exports';
export const SOUND_EXPORTS = 'sound_exports';

/** Whether a plugin's option is on: false while the list is not read or the plugin is off. */
export function optionOn(list: PluginList | null, id: string, key: string): boolean {
  const p = Array.isArray(list?.plugins) ? list.plugins.find((x) => x.id === id) : undefined;
  return !!p && p.enabled && p.state.state !== 'unavailable' && Array.isArray(p.options) && p.options.some((o) => o.key === key && o.on);
}

/**
 * The options that ask a question before they turn on (MemoryWarningDialog's `what`), by plugin
 * and key; null for one that switches at once. Model exports: a Full export can use about 11 GB.
 */
export function optionQuestion(id: string, key: string): 'model' | null {
  return id === DEVTOOLS_PLUGIN && key === MODEL_EXPORTS ? 'model' : null;
}

/** Live telemetry's plugin id: switching it on is never one click. */
export const TELEMETRY_PLUGIN = 'tools.starorg.telemetry';

/** The telemetry bridge's and Virpil LEDs' plugin ids. */
export const BRIDGE_PLUGIN = 'tools.starorg.bridge';
export const VIRPIL_PLUGIN = 'tools.starorg.virpil';

/** Joystick slots' plugin id. */
export const JOYSTICKS_PLUGIN = 'tools.starorg.joysticks';
export const SETTINGS_BACKUP_PLUGIN = 'tools.starorg.settingsbackup';

/** The Trade log's plugin id. */
export const TRADE_LOG_PLUGIN = 'tools.starorg.tradelog';

/** Navigation's plugin id. */
export const NAV_PLUGIN = 'tools.starorg.nav';

/** Dumper's Repo's plugin id: its switch is `settings.network.dumpers`. */
export const DUMPERS_PLUGIN = 'tools.starorg.dumpers';

/**
 * Whether the app's copy of the settings is behind the plugin host: Dumper's Repo's switch is
 * `network.dumpers`, which the host also changes, and a settings save sends the whole copy, so
 * a stale one would write the old switch back. False when either is not read yet.
 */
export function settingsBehind(list: PluginList | null, settings: { network: { dumpers: boolean } } | null): boolean {
  const row = Array.isArray(list?.plugins) ? list.plugins.find((p) => p.id === DUMPERS_PLUGIN) : undefined;
  return !!row && !!settings && row.enabled !== settings.network.dumpers;
}

/**
 * What a page needs to know about a plugin:
 * - `loading`: not known yet; draw nothing for it (never on first and off a moment later).
 * - `on`: its switch is on, whatever its state; its parts show as they are.
 * - `off`: its switch is off; its parts are gone or one line (PluginOff.svelte).
 * - `unavailable`: not in this version; only its row in Settings says why.
 * - `unknown`: the list could not be read or does not have it; its parts show as they are.
 */
export type PluginPhase = 'loading' | 'on' | 'off' | 'unavailable' | 'unknown';

export function pluginPhase(list: PluginList | null, id: string, failed = false): PluginPhase {
  if (!list) return failed ? 'unknown' : 'loading';
  const p = Array.isArray(list.plugins) ? list.plugins.find((x) => x.id === id) : undefined;
  if (!p) return 'unknown';
  if (p.state.state === 'unavailable') return 'unavailable';
  return p.enabled ? 'on' : 'off';
}

/**
 * The plugin is not in this version: the list was read and has no row for it (the relay since 2.3),
 * or its row says so. A host that could not build its list says nothing about it.
 */
export function pluginAbsent(list: PluginList | null, id: string): boolean {
  if (!list || !Array.isArray(list.plugins)) return false;
  const p = list.plugins.find((x) => x.id === id);
  return p ? p.state.state === 'unavailable' : !list.error;
}

/** Not in this version, or a plugin the player installs and has not: nothing outside the Plugins list offers it. */
export function notInstalled(list: PluginList | null, id: string): boolean {
  const p = Array.isArray(list?.plugins) ? list.plugins.find((x) => x.id === id) : undefined;
  return pluginAbsent(list, id) || (!!p?.package && !p.package.installed);
}

/** The plugins as a tree: each under the first plugin it needs, in the host's order. */
export interface PluginNode {
  plugin: PluginInfo;
  /** The one it sits under; null at the top. */
  parent: PluginInfo | null;
  kids: PluginNode[];
}

export function pluginTree(rows: readonly PluginInfo[]): PluginNode[] {
  const byId = new Map(rows.map((p) => [p.id, p]));
  const parentOf = (p: PluginInfo) => p.requires.map((r) => byId.get(r.id)).find((r) => r && r.id !== p.id) ?? null;
  /** The host refuses circles; a list that has one still shows every row, at the top. */
  const circles = (p: PluginInfo) => {
    const seen = new Set<string>();
    for (let q: PluginInfo | null = p; q; q = parentOf(q)) {
      if (seen.has(q.id)) return true;
      seen.add(q.id);
    }
    return false;
  };
  const under = (parent: PluginInfo | null): PluginNode[] =>
    rows
      .filter((p) => (circles(p) ? parent === null : parentOf(p) === parent))
      .map((plugin) => ({ plugin, parent, kids: circles(plugin) ? [] : under(plugin) }));
  return under(null);
}

/** A row's group; a row from before the field (an older sample) is the app's own. */
export function partyOf(p: PluginInfo): PluginParty {
  return p.party === 'third' ? 'third' : 'first';
}

/** A row for a plugin the user signed with a key of their own; no shipped build has one. */
export function isPrivateSlot(p: PluginInfo): boolean {
  return !!p.package && /^tools\.starorg\.private\d+$/.test(p.id);
}

/** A private row with nothing installed in it: room for a plugin, not a plugin. */
export function isEmptySlot(p: PluginInfo): boolean {
  return isPrivateSlot(p) && !p.package?.installed;
}

/** A sandboxed plugin that is not installed has nothing a switch could turn on. */
export const isInstalled = (p: PluginInfo): boolean => !p.package || !!p.package.installed;

/** The Plugins list's groups, in this order; the headings are the list's and the rail's. */
export type PluginGroupId = PluginParty | 'private';
export const PARTY_TITLES: Record<PluginGroupId, string> = {
  first: 'StarOrg',
  third: 'Other services and makers',
  private: 'Plugins from a file',
};

export interface PluginGroup {
  party: PluginGroupId;
  title: string;
  rows: PluginInfo[];
  /** Each group's own tree: a plugin under one it needs only when both are in the group. */
  tree: PluginNode[];
}

/** The rows in their groups, the host's order kept inside each; an empty group is left out. */
export function pluginGroups(rows: readonly PluginInfo[]): PluginGroup[] {
  const groupOf = (p: PluginInfo): PluginGroupId => (isPrivateSlot(p) ? 'private' : partyOf(p));
  return (['first', 'third', 'private'] as const)
    .map((party) => {
      const mine = rows.filter((p) => groupOf(p) === party && !isEmptySlot(p));
      return { party, title: PARTY_TITLES[party], rows: mine, tree: pluginTree(mine) };
    })
    .filter((g) => g.rows.length > 0);
}

/** Every group's tree, one after the other: the rail's order and its keyboard's. */
export function groupedTree(rows: readonly PluginInfo[]): PluginNode[] {
  return pluginGroups(rows).flatMap((g) => g.tree);
}

/** The ids above `id`, outermost first. */
export function pluginParents(nodes: readonly PluginNode[], id: string): string[] {
  for (const n of nodes) {
    if (n.plugin.id === id) return [];
    const below = pluginParents(n.kids, id);
    if (below.length || n.kids.some((k) => k.plugin.id === id)) return [n.plugin.id, ...below];
  }
  return [];
}

/** A plugin it needs that is off, stopped or not here: it cannot run until that one does. */
export function missingProvider(p: PluginInfo, rows: readonly PluginInfo[]): PluginInfo | null {
  for (const r of p.requires) {
    const q = rows.find((x) => x.id === r.id);
    if (q && (!q.enabled || q.state.state === 'unavailable')) return q;
  }
  return null;
}

/** The small mark beside a plugin in a tree: its shape and its words say the state, not its colour. */
export interface PluginMark {
  mark: 'on' | 'off' | 'attention';
  words: string;
}

/** Waiting for something that comes by itself: nothing for the user to do. */
const BY_ITSELF = new Set(['connecting', 'waiting_for_game', 'in_lobby']);

export function pluginMark(p: PluginInfo, rows: readonly PluginInfo[]): PluginMark {
  if (p.state.state === 'unavailable') return { mark: 'off', words: 'not in this version' };
  if (!isInstalled(p)) return { mark: 'off', words: 'not installed' };
  if (p.package && !['ready', 'changing'].includes(p.package.state)) return { mark: 'attention', words: 'needs attention' };
  if (!p.enabled) return { mark: 'off', words: 'off' };
  const needs = missingProvider(p, rows);
  if (needs) return { mark: 'off', words: `on, but needs ${needs.name}` };
  if (p.state.state === 'failed') return { mark: 'attention', words: 'needs attention' };
  if (p.state.state === 'waiting' && p.state.cause.kind === 'own' && !BY_ITSELF.has(p.state.cause.reason.code)) return { mark: 'attention', words: 'needs attention' };
  return { mark: 'on', words: 'on' };
}

/** "3 of 5 plugins on" */
export function pluginsSummary(rows: readonly PluginInfo[]): string {
  const here = rows.filter((p) => p.state.state !== 'unavailable' && isInstalled(p));
  return `${here.filter((p) => p.enabled).length} of ${here.length} plugins on`;
}

/** The DOM id of a plugin's switch, and the section other screens ask for (`app.settingsSection`). */
export const pluginAnchor = (id: string): string => `plugin-${id}`;

/** The plugin a section id names (`plugin-tools.starorg.bridge`), or null. */
export function pluginOfAnchor(anchor: string): string | null {
  const m = /^plugin-([a-z0-9]+(?:[.-][a-z0-9]+)+)$/.exec(anchor);
  return m && m[1]!.includes('.') ? m[1]! : null;
}

export interface Chip {
  label: string;
  tone: StatusTone;
}

/** The state as a text chip (never colour alone). */
export function chipOf(p: PluginInfo): Chip {
  switch (p.state.state) {
    case 'off':
      return { label: 'Off', tone: 'muted' };
    case 'running':
      return { label: 'On', tone: 'success' };
    case 'waiting':
      // A plugin that keeps trying after an error says so in its reason's code (the relay).
      if (p.state.cause.kind === 'own' && p.state.cause.reason.code.startsWith('error_')) return { label: 'Error', tone: 'destructive' };
      return { label: 'Waiting', tone: 'warning' };
    case 'failed':
      return { label: 'Stopped', tone: 'destructive' };
    case 'unavailable':
      return { label: 'Not in this version', tone: 'muted' };
  }
}

/** A reason part as a sentence: first letter up, a full stop unless it has one. */
export function sentence(text: string): string {
  const t = text.trim();
  if (!t) return t;
  const s = t[0]!.toUpperCase() + t.slice(1);
  return /[.!?]$/.test(s) ? s : `${s}.`;
}

/** A reason part after a colon: first letter down unless it starts a name, no full stop. */
function part(text: string): string {
  const t = text.trim().replace(/[.]$/, '');
  return t;
}

export interface StateLine {
  /** The line under the chip; `null`: none. */
  text: string | null;
  /** A link to the Settings section where it is fixed. */
  link: { anchor: string; label: string } | null;
  /** "Try again". */
  retry: boolean;
}

/** The line under the chip, per spec section 10's table. `list` names providers' settings. */
export function stateLine(p: PluginInfo, list: PluginList): StateLine {
  const none: StateLine = { text: null, link: null, retry: false };
  const s = p.state;
  switch (s.state) {
    case 'off':
      return none;
    case 'running':
      return { ...none, text: p.activity };
    case 'failed':
      return { text: `Stopped after an error: ${part(s.text)}.`, link: null, retry: true };
    case 'unavailable':
      if (s.why === 'provider' && s.provider) return { ...none, text: `Needs ${s.provider.name}, which is not in this version.` };
      if (s.why === 'store_build') return { ...none, text: 'Not in the Microsoft Store version.' };
      if (s.why === 'platform') return { ...none, text: 'Not available on this system.' };
      return { ...none, text: 'This build does not include it.' };
    case 'waiting': {
      const c = s.cause;
      if (c.kind === 'own') {
        return { text: sentence(c.reason.text), link: c.reason.fix ? { anchor: c.reason.fix, label: `Open ${p.name} settings` } : null, retry: false };
      }
      const provider = list.plugins.find((x) => x.id === c.id);
      const anchor = c.reason?.fix ?? provider?.setup ?? null;
      const link = anchor ? { anchor, label: `Open ${c.name} settings` } : null;
      switch (c.state) {
        case 'off':
          return { text: `Waiting for ${c.name}, which is off.`, link, retry: false };
        case 'failed':
          return { text: `Waiting for ${c.name}, which stopped after an error.`, link, retry: false };
        case 'unavailable':
          return { text: `Waiting for ${c.name}, which is not in this version.`, link: null, retry: false };
        case 'waiting':
          return { text: c.reason ? `Waiting for ${c.name}: ${part(c.reason.text)}.` : `Waiting for ${c.name}.`, link, retry: false };
      }
    }
  }
}

/** Under the state line for a session-only plugin. */
export const SESSION_ONLY_TEXT = 'Off again at every start of the app.';

/** "Needs: Live telemetry", "Used by: Telemetry bridge"; `null` when empty. */
export function refsText(label: 'Needs' | 'Used by', refs: PluginRef[]): string | null {
  return refs.length ? `${label}: ${refs.map((r) => r.name).join(', ')}` : null;
}

export interface ConfirmText {
  title: string;
  lines: string[];
  confirm: string;
}

/** Switching a provider off that others need (spec section 10). The last line is the provider's own note. */
export function pauseConfirm(p: PluginInfo, pauses: PluginRef[]): ConfirmText {
  const lines = [`This also pauses: ${pauses.map((r) => r.name).join(', ')}.`, `Paused plugins keep their switches and start again when ${p.name} is back on.`];
  if (p.note) lines.push(p.note);
  return { title: `Turn off ${p.name}?`, lines, confirm: 'Turn off' };
}

/** A dependent switched on while its provider is off: its switch is saved, then this. */
export function providerConfirm(dep: PluginInfo, provider: PluginInfo): ConfirmText {
  const lines = [`${provider.name} is off.`];
  if (provider.id === TELEMETRY_PLUGIN) lines[0] = `${provider.name} is off. Setting it up takes a game channel and adds one line to that channel's USER.cfg.`;
  return { title: `${dep.name} needs ${provider.name}`, lines, confirm: `Open ${provider.name} setup` };
}

/** The provider a just-switched-on plugin waits for because it is off, if any. */
export function offProvider(p: PluginInfo, list: PluginList): PluginInfo | null {
  if (!p.enabled || p.state.state !== 'waiting' || p.state.cause.kind !== 'provider' || p.state.cause.state !== 'off') return null;
  const id = p.state.cause.id;
  return list.plugins.find((x) => x.id === id) ?? null;
}

const TRUSTED: Record<string, string> = {
  install: 'reads the game install folder',
  'user-cfg': "adds and removes its own lines in a channel's USER.cfg",
  'user-folder': "writes the game's user folder and USER.cfg of a channel, only when you put a copy back",
  'pick-folder': 'writes into the one folder you pick',
  'game-log': 'reads Game.log and the logbackups folder',
  'game-exe': "reads the game's data layout from StarCitizen.exe",
  'game-port': "connects to the game's own service on this PC",
  'app-data': "reads and writes the app's own data folders",
  'game-data': "asks the app's game data",
  'listen-loopback': 'opens a server on this PC only (127.0.0.1)',
  'net-user-address': 'connects to the one relay address you enter, and nowhere else',
  press: 'asks for key presses through the app (only with "Allow game actions" on)',
  services: "reads Live telemetry's sessions, missions and settings",
};

/** What one grant lets the plugin do, in plain words. */
export function grantText(g: PluginGrant): string {
  switch (g.capability) {
    case 'trusted':
      return TRUSTED[g.scope] ?? g.scope;
    case 'publish':
      return `fills the ${g.scope} signals`;
    case 'signals':
      return `reads the ${g.scope} signals`;
    case 'signal_sources':
      return `accepts values from: ${g.scope.split(',').join(', ')}`;
    case 'frames':
      return g.scope === 'bridge-v1' ? 'reads the 1.x bridge frame (wallet and own handle removed)' : 'reads the whole frame from the game';
    case 'net':
      return `connects to ${g.scope}`;
    case 'storage':
      return `keeps up to ${g.scope} of its own data`;
    case 'actions':
      return 'may raise input events';
    case 'hid':
      return `writes to a device: ${g.scope}`;
    default:
      return g.scope ? `${g.capability}: ${g.scope}` : g.capability;
  }
}

/** "Keeps Live telemetry running with its screen closed" for a plugin that holds a provider now. */
export function holdsText(p: PluginInfo, list: PluginList): string | null {
  const held = list.plugins.filter((x) => x.held_by.includes(p.id));
  return held.length ? `Keeps ${held.map((x) => x.name).join(', ')} running with its screen closed.` : null;
}

/** Audit kinds in words. */
export function auditKindText(kind: string): string {
  return (
    {
      granted: 'Granted',
      revoked: 'Revoked',
      denied: 'Refused',
      started: 'Started',
      stopped: 'Stopped',
      failed: 'Failed',
      press: 'Key press',
    } as Record<string, string>
  )[kind] ?? kind;
}

/** The card shows when there is a row or an error to show. */
export function cardShown(list: PluginList | null): boolean {
  return !!list && (!!list.error || list.plugins.length > 0);
}
