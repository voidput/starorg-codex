/**
 * Words for the Plugins list (docs/plans/specs/v2-plugin-host.md, section 10): the state chip
 * and the line under it, the two confirms, and what a plugin may do in plain words. Every
 * string of the card sits here, so a rename (the spec's Open 1) is one file. Pure: no store,
 * no DOM, so node tests read it.
 */
import type { PluginGrant, PluginInfo, PluginList, PluginRef } from './contract/plugins';
import type { StatusTone } from './format';

/** The telemetry relay's plugin id: its row has its own controls (RelayPluginRow.svelte). */
export const RELAY_PLUGIN = 'tools.starorg.relay';

/** The local MCP server's plugin id: its row holds the connection details (McpPluginRow.svelte). */
export const MCP_PLUGIN = 'tools.starorg.mcp';

/** The MCP server's row in the Plugins list: its settings anchor (`MCP_SETUP` in plugins/mod.rs). */
export const MCP_ROW = 'mcp-server';

/** The element id of a plugin's row when the row is its settings (the MCP server's), else null. */
export function ownRow(id: string): string | null {
  return id === MCP_PLUGIN ? MCP_ROW : null;
}

/** Live telemetry's plugin id: switching it on is never one click. */
export const TELEMETRY_PLUGIN = 'tools.starorg.telemetry';

/** The telemetry bridge's and Virpil LEDs' plugin ids. */
export const BRIDGE_PLUGIN = 'tools.starorg.bridge';
export const VIRPIL_PLUGIN = 'tools.starorg.virpil';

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
