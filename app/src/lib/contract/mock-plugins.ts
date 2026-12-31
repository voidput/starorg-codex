/**
 * The Plugins list in the in-browser mock. No JSON import here, so node can load it.
 *
 * By default: the Rust sample `plugins_list` (the real host over scripted plugins: Live
 * telemetry waiting for a channel, the bridge waiting on it, the MCP server off, an example
 * stopped after an error, one not in this build, and a running pair). `&plugins=none`: no
 * plugin (the card is hidden); `&plugins=error`: the host refused the compiled-in set.
 * `&plugins=off|mix|on|nodevices`: the app's own plugins over the other mocks' switches: all
 * off, some on, all on, and a build without device support. `&plugins=slow`: the list comes late.
 * `&plugins=packages`: sandboxed plugins too (mock-plugin-packages.ts); `&plugins=private`: the
 * user's own ones, over a running Live telemetry (mock-private-plugins.ts). `&relayplugin=<state>`:
 * the relay as a plugin to install (mock-relay-slot.ts).
 *
 * Switches change the demo's state with the host's rules in small: a provider with switched-on
 * dependents asks first, Live telemetry needs its setup, a plugin not in this build is
 * refused, a paused dependent keeps its switch and waits.
 */
import type * as T from './types';
import type { RelayBlock, RelayStatus } from './relay';
import { isPrivateSlot } from '../plugins.ts';
import { type PackagesSamples, createPackagesMock } from './mock-plugin-packages.ts';
import { type RelayPluginDemo, relayPluginPackages } from './mock-relay-slot.ts';

export function pluginsMockFor(param: string | null, sample: T.PluginList | undefined): T.PluginList {
  const base: T.PluginList = sample ? structuredClone(sample) : { api: '1', error: null, plugins: [] };
  if (param !== null && OWN_SETS.has(param)) return { ...base, plugins: [...base.plugins.filter((p) => p.id.startsWith('tools.starorg.')).map((p) => ({ ...p, enabled: false, state: { state: 'off' as const }, activity: null })), virpilRow(param === 'nodevices')] };
  if (param === 'private') return { ...base, plugins: base.plugins.filter((p) => p.id.startsWith('tools.starorg.')).map((p) => (NEEDS_SETUP.has(p.id) ? { ...p, enabled: true, state: { state: 'running' as const }, activity: 'Streaming' } : p)) };
  if (param === 'none') return { ...base, plugins: [] };
  if (param === 'error') return { ...base, plugins: [], error: 'com.example.panel: requires com.example.missing, which is not registered' };
  return base;
}

/** `?plugins=` values that show the app's own plugins only, following the other mocks. */
export const OWN_SETS = new Set(['off', 'mix', 'on', 'nodevices']);

/** Virpil LEDs, as crates/starorg-plugin-virpil/plugin.toml (the Rust sample has no device plugin). */
function virpilRow(gone: boolean): T.PluginInfo {
  return {
    id: 'tools.starorg.virpil',
    name: 'Virpil LEDs',
    description: 'Lists Virpil devices and keeps the lights you set up. No light changes yet: nothing is sent to a device.',
    version: '0.1.0',
    kinds: ['device'],
    experimental: true,
    session_only: false,
    tier: 'Built-in',
    party: 'third',
    enabled: false,
    state: gone ? { state: 'unavailable', why: 'not_in_this_build', provider: null } : { state: 'off' },
    activity: null,
    requires: [{ id: 'tools.starorg.telemetry', name: 'Live telemetry' }],
    optional: [],
    used_by: [],
    held_by: [],
    grants: [],
    setup: 'devices',
    note: null,
    options: [],
  };
}

const NEEDS_SETUP = new Set(['tools.starorg.telemetry']);
const RELAY = 'tools.starorg.relay';
const JOYSTICKS = 'tools.starorg.joysticks';
const NAV = 'tools.starorg.nav';
const SETTINGSBACKUP = 'tools.starorg.settingsbackup';
const TRADELOG = 'tools.starorg.tradelog';
const DEVTOOLS = 'tools.starorg.devtools';
const DUMPERS = 'tools.starorg.dumpers';

const NEED: Partial<Record<RelayBlock, string>> = {
  no_address: "the relay's address",
  no_room: 'a room',
  no_door: "the room's password or an invite",
  signed_out: 'a sign-in to this relay',
  no_groups: 'at least one kind of data',
};

/** The relay row's own state, as plugins/relay/mod.rs `readiness_of`. */
export function relayRowState(s: RelayStatus): T.PluginInfo['state'] {
  const own = (code: string, text: string): T.PluginInfo['state'] => ({ state: 'waiting', cause: { kind: 'own', reason: { code, text, fix: 'tele-relay' } } });
  const host = s.host ?? 'the relay';
  switch (s.publisher.state) {
    case 'connected':
      return { state: 'running' };
    case 'connecting':
      return own('connecting', `connecting to ${host}`);
    case 'waiting':
      return own('in_lobby', `waiting for someone in the room at ${host} to let you in`);
    case 'needs_sign_in':
      return own('sign_in_expired', `the sign-in to ${host} has ended: sign in again. Nothing is sent`);
    case 'replaced':
      return own('error_replaced', 'another connection of your account took over: retry to share from here again. Nothing is sent');
    case 'refused':
      return own('error_refused', `the relay ${s.host ?? ''} refused the connection: check the room and its password. Nothing is sent`);
    case 'unreachable':
      return own('error_unreachable', `cannot reach ${host}, trying again by itself. Nothing is sent`);
    case 'off': {
      const missing = s.blocked_by.filter((b) => NEED[b]);
      if (missing.length) return own(missing[0]!, `still needed: ${missing.map((b) => NEED[b]).join(', ')}. Nothing is sent`);
      return own('waiting_for_game', 'waiting for Live telemetry to stream the game. Nothing is sent until then');
    }
  }
}

/** The relay mock behind the relay's row: the plugin's switch is the relay's, as in the app. */
export interface PluginsMockCtx {
  relay(): RelayStatus;
  setRelayPlugin(on: boolean): void;
  /** `?relay=<state>`: show the relay's own state, not Live telemetry's. */
  telemetryRuns: boolean;
  /** Joystick slots' switch, the same one whatever `?plugins=` says (mock-joysticks.ts). */
  joysticks?: { get(): boolean; set(on: boolean): void };
  /** Navigation's, the same way (mock-nav.ts). */
  nav?: { get(): boolean; set(on: boolean): void };
  /** Settings backup's, the same way (mock-settingsbackup.ts). */
  settingsbackup?: { get(): boolean; set(on: boolean): void };
  /** The Trade log's, the same way (mock-tradelog.ts). */
  tradelog?: { get(): boolean; set(on: boolean): void };
  /** `?plugins=off|mix|on`: each plugin's switch is the one of its own mock. */
  switches?: Record<string, { get(): boolean; set?(on: boolean): void }>;
  /** An option changed (Developer tools' exports: the other mocks follow it). */
  options?(id: string, key: string, on: boolean): void;
  /** Developer tools' switch: the settings mock's Developer mode, whatever `?plugins=` says. */
  devtools?: { get(): boolean; set(on: boolean): void };
  /** Dumper's Repo's switch: the settings mock's `network.dumpers`, the same way. */
  dumpers?: { get(): boolean; set(on: boolean): void };
  /** `?relayplugin=<state>`: the relay is a plugin to install (mock-relay-slot.ts). */
  relaySlot?: { demo: RelayPluginDemo; samples: PackagesSamples };
  /** `?plugins=packages`: sandboxed plugins, from the Rust samples. */
  packages?: PackagesSamples;
}

export function createPluginsMock(start: T.PluginList, audit: T.PluginAudit | undefined, ctx?: PluginsMockCtx) {
  const list: T.PluginList = structuredClone(start);
  if (ctx?.packages) {
    const more = structuredClone(ctx.packages.list);
    list.plugins.push(...more.plugins);
    list.packages = more.packages;
  }
  const listeners = new Set<(l: T.PluginList) => void>();
  const failed = new Set(list.plugins.filter((p) => p.state.state === 'failed').map((p) => p.id));
  const byId = (id: string) => list.plugins.find((p) => p.id === id);
  /** The rows follow the other mocks' switches, as the host reads each plugin's own. */
  function followSwitches() {
    for (const [id, own] of [[JOYSTICKS, ctx?.joysticks], [NAV, ctx?.nav], [SETTINGSBACKUP, ctx?.settingsbackup], [TRADELOG, ctx?.tradelog]] as const) {
      const p = byId(id);
      if (!p || !own || p.enabled === own.get()) continue;
      p.enabled = own.get();
      settle();
    }
    for (const [id, own] of [[DEVTOOLS, ctx?.devtools], [DUMPERS, ctx?.dumpers]] as const) {
      const d = byId(id);
      if (!own || !d || d.state.state === 'unavailable') continue;
      d.enabled = own.get();
      d.state = d.enabled ? { state: 'running' } : { state: 'off' };
    }
    if (!ctx?.switches) return;
    for (const [id, s] of Object.entries(ctx.switches)) {
      const p = byId(id);
      if (!p || p.state.state === 'unavailable') continue;
      p.enabled = s.get();
      if (p.state.state === 'waiting' && p.state.cause.kind === 'own' && id !== RELAY) p.state = { state: 'running' };
    }
    settle();
  }
  const now = (): T.PluginList => {
    followSwitches();
    followRelay();
    return withoutEmptySlots(structuredClone(list));
  };

  /** With Developer tools off a private row stops, and one with nothing in it is not listed. */
  function withoutEmptySlots(l: T.PluginList): T.PluginList {
    if (!l.packages || ctx?.devtools?.get() !== false) return l;
    l.plugins = l.plugins.filter((p) => !isPrivateSlot(p) || p.package?.installed);
    for (const p of l.plugins) {
      if (!isPrivateSlot(p) || p.package!.state !== 'ready') continue;
      const text = 'Private plugins run only while Developer tools is on';
      Object.assign(p.package!, { state: 'needs_developer_tools', text });
      if (p.enabled) Object.assign(p, { state: { state: 'waiting', cause: { kind: 'own', reason: { code: 'needs_developer_tools', text, fix: null } } }, activity: null });
    }
    if (!l.plugins.some((p) => p.package) && !toTakeAway()) delete l.packages;
    return l;
  }

  function followRelay() {
    const p = byId(RELAY);
    if (!p || !ctx) return;
    const s = ctx.relay();
    // A build without the relay registers no such plugin (app/src-tauri/src/plugins/mod.rs).
    if (!s.available) {
      list.plugins = list.plugins.filter((x) => x.id !== RELAY);
      return;
    }
    const t = byId('tools.starorg.telemetry');
    if (ctx.telemetryRuns && !ctx.switches && t) {
      t.enabled = true;
      t.state = { state: 'running' };
    }
    // Not there or stopped: the switch as it was, whatever the relay says.
    if (p.package && p.package.state !== 'ready') return settle();
    p.enabled = s.plugin;
    settle();
    if (p.enabled && s.settings.enabled && !(p.state.state === 'waiting' && p.state.cause.kind === 'provider')) p.state = relayRowState(s);
    p.activity = p.state.state !== 'running' ? null : !s.settings.enabled ? 'Not sharing. Nothing is sent' : `Sharing with ${s.host}: ${s.groups.filter((g) => g.sends).map((g) => g.group).join(', ')}`;
  }

  /** Every dependent (any number of hops) of `id`. */
  function dependents(id: string): T.PluginInfo[] {
    const out: T.PluginInfo[] = [];
    const todo = [id];
    while (todo.length) {
      const k = todo.pop()!;
      for (const p of list.plugins) if (p.requires.some((r) => r.id === k) && !out.includes(p)) (out.push(p), todo.push(p.id));
    }
    return out;
  }

  /** States again, in start order (providers come first in the list). */
  function settle() {
    for (const p of list.plugins) {
      if (p.state.state === 'unavailable') continue;
      if (p.enabled && p.package && p.package.state !== 'ready') {
        p.state = { state: 'waiting', cause: { kind: 'own', reason: { code: p.package.state, text: p.package.text, fix: null } } };
        p.activity = null;
        continue;
      }
      if (!p.enabled) {
        p.state = { state: 'off' };
        p.activity = null;
        continue;
      }
      const req = p.requires.map((r) => byId(r.id)).find((r) => r && r.state.state !== 'running');
      if (req) {
        const s = req.state;
        const state: T.PluginProviderState = s.state === 'off' ? 'off' : s.state === 'failed' ? 'failed' : s.state === 'unavailable' ? 'unavailable' : 'waiting';
        const reason = s.state === 'waiting' ? (s.cause.kind === 'own' ? s.cause.reason : s.cause.reason) : s.state === 'failed' ? { code: 'failed', text: s.text, fix: null } : null;
        p.state = { state: 'waiting', cause: { kind: 'provider', id: req.id, name: req.name, state, reason } };
        p.activity = null;
        continue;
      }
      if (p.state.state === 'waiting' && p.state.cause.kind === 'own') continue;
      if (failed.has(p.id)) {
        p.state = { state: 'failed', text: 'the example page could not open its window' };
        continue;
      }
      p.state = { state: 'running' };
    }
    for (const p of list.plugins) p.held_by = list.plugins.filter((d) => d.state.state === 'running' && d.requires.some((r) => r.id === p.id) && d.kinds.includes('sink')).map((d) => d.id);
  }

  const result = (outcome: T.PluginSetOutcome, extra: Partial<T.PluginSetResult> = {}): T.PluginSetResult => ({ outcome, pauses: [], setup: null, message: null, list: now(), ...extra });

  const handlers = {
    plugins_list: (): T.PluginList => now(),
    plugin_set_enabled: ({ req }: { req: T.PluginSetRequest }): T.PluginSetResult => {
      const p = byId(req.id);
      if (!p) return result('refused', { message: `no plugin ${req.id}` });
      if (p.state.state === 'unavailable') return result('refused', { message: 'not available in this version of the app' });
      if (req.enabled && NEEDS_SETUP.has(p.id)) return result('needs_setup', { setup: p.setup });
      if (!req.enabled) {
        const pauses = dependents(p.id).filter((d) => d.enabled && (d.state.state === 'running' || d.state.state === 'waiting'));
        if (pauses.length && !req.confirm) return result('needs_confirm', { pauses: pauses.map((d) => ({ id: d.id, name: d.name })) });
      }
      if (p.id === RELAY && ctx) {
        ctx.setRelayPlugin(req.enabled);
        return result('done');
      }
      if (p.id === DEVTOOLS && ctx?.devtools) {
        ctx.devtools.set(req.enabled);
        return result('done');
      }
      if (p.id === DUMPERS && ctx?.dumpers) {
        ctx.dumpers.set(req.enabled);
        return result('done');
      }
      ctx?.switches?.[p.id]?.set?.(req.enabled);
      if (p.id === JOYSTICKS) ctx?.joysticks?.set(req.enabled);
      if (p.id === NAV) ctx?.nav?.set(req.enabled);
      if (p.id === SETTINGSBACKUP) ctx?.settingsbackup?.set(req.enabled);
      if (p.id === TRADELOG) ctx?.tradelog?.set(req.enabled);
      p.enabled = req.enabled;
      if (!req.enabled) failed.delete(p.id);
      settle();
      return result('done');
    },
    plugin_retry: ({ req }: { req: { id: string } }): T.PluginList => {
      settle();
      void req;
      return now();
    },
    plugins_audit: (): T.PluginAudit => structuredClone(audit ?? { entries: [] }),
    plugin_set_option: ({ req }: { req: { id: string; key: string; on: boolean; value?: string } }): T.PluginList => {
      const o = byId(req.id)?.options?.find((x) => x.key === req.key);
      if (!o) throw { code: 'invalid', message: `${req.key} is not an option of ${req.id}` };
      if (req.value !== undefined || o.choices) {
        if (!o.choices?.includes(req.value ?? '')) throw { code: 'invalid', message: `${req.value} is not one of the choices of ${req.key}` };
        o.value = req.value;
        return now();
      }
      o.on = req.on;
      ctx?.options?.(req.id, req.key, req.on);
      return now();
    },
  };
  const samples = ctx?.relaySlot?.samples ?? ctx?.packages;
  const { toTakeAway, ...plain } = createPackagesMock(() => list.plugins, now, samples, (name) => {
    if (list.packages) list.packages[name] = false;
  });
  const packages = ctx?.relaySlot ? relayPluginPackages(ctx.relaySlot.demo, plain, list, now, (on) => ctx.setRelayPlugin(on)) : plain;
  return {
    /** The relay's package state now; empty while it is built in. */
    relayPackage: (): string => byId(RELAY)?.package?.state ?? '',
    handlers: { ...handlers, ...packages },
    onChange(cb: (l: T.PluginList) => void): () => void {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    changed(): void {
      const l = now();
      for (const cb of listeners) cb(l);
    },
  };
}
