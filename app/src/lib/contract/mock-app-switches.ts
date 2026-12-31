/**
 * App switches in the browser mock: the rules of contract/app_switches.rs over the mock's own
 * parts, so a switch in a cockpit and the same switch in Settings agree. Pure, node tests
 * (tests/appswitches.test.ts).
 */
import type { AppSwitchAsk, AppSwitchCommandMap, AppSwitchId, AppSwitchPhase, AppSwitchState } from './appSwitches';
import type { CommandMap } from './client';
import type { RelayStatus } from './relay';
import { RELAY_PLUGIN } from '../plugins.ts';
import { SWITCH_LABEL, SWITCH_PLUGIN } from '../designer/appSwitch.ts';

type Need = 'telemetry_status' | 'telemetry_start' | 'telemetry_stop' | 'telemetry_alerts' | 'telemetry_alerts_mute' | 'game_overlay_status' | 'game_overlay_set' | 'overlay_status' | 'overlay_configure' | 'relay_status' | 'set_relay_settings' | 'plugins_list' | 'plugin_set_enabled';
/** The mock's handlers the switches call. */
export type SwitchParts = { [K in Need]: (a: CommandMap[K][0]) => CommandMap[K][1] | Promise<CommandMap[K][1]> };

const PLUGIN = SWITCH_PLUGIN;
const IDS: readonly AppSwitchId[] = ['telemetry', 'alert_sounds', 'game_overlay', 'stream_overlay', 'relay', ...(Object.keys(PLUGIN) as AppSwitchId[])];

/** On asks, always (Rust: `AppSwitch::turning_on` `Asks`); another plugin asks until it ran. */
const ASKS: readonly AppSwitchId[] = ['stream_overlay', 'relay', 'plugin_bridge', 'plugin_dumpers'];

const state = (id: AppSwitchId, name: string, on: boolean | null, why: string | null = null, phase: AppSwitchPhase | null = null): AppSwitchState => {
  const reason = on ? null : on === null ? (why ?? 'Not known now') : why;
  return { id, name, on, phase: on ? phase : null, available: !reason, reason, asks: ASKS.includes(id) };
};
const GAME_OVERLAY_FAILED: readonly (string | null)[] = ['library_missing', 'library_too_old', 'desktop_cannot', 'page_failed', 'error', 'stopped'];
const relayPhase = (r: RelayStatus): AppSwitchPhase | null => {
  const s = r.publisher.state;
  if (s === 'connected') return r.blocked_by.length ? 'waiting' : null;
  return s === 'off' || s === 'waiting' ? 'waiting' : s === 'connecting' || s === 'unreachable' ? 'not_connected' : 'failed';
};
/** A part that cannot be read is a switch whose state is not known; the others stay as they are. */
const read1 = async <T>(p: () => T | Promise<T>): Promise<T | null> => {
  try {
    return await p();
  } catch {
    return null;
  }
};

/** Why nothing is shared from here (Rust: `relay_plugin_off`). */
function relayPluginOff(l: CommandMap['plugins_list'][1] | null): string {
  const p = l?.plugins.find((x) => x.id === RELAY_PLUGIN);
  if (p?.package && !p.package.installed) return 'Install its plugin in the app first';
  return p?.enabled ? 'Its plugin cannot run now' : 'Turn on its plugin in the app first';
}

export function createAppSwitchesMock(h: SwitchParts, fail: (code: 'invalid', message: string) => never) {
  const asks = new Set<(a: AppSwitchAsk) => void>();
  /** The plugins that ran since the page opened. */
  const ran = new Set<AppSwitchId>();
  async function read(): Promise<AppSwitchState[]> {
    const out: AppSwitchState[] = [];
    const t = await read1(() => h.telemetry_status({}));
    const channel = t?.channels.find((c) => c.offered);
    out.push(t ? state('telemetry', 'Live telemetry', !!t.streaming, !t.settings.enabled ? 'Turn on Live telemetry in the app first' : t.replay ? 'A recording is playing' : channel ? null : 'Choose a game channel in the app first') : state('telemetry', 'Live telemetry', null));
    const a = (await read1(() => h.telemetry_alerts({})))?.settings;
    out.push(state('alert_sounds', 'Alert sounds', a ? a.notifications === 'in_app_sound' && !a.sounds.muted : null));
    const g = await read1(() => h.game_overlay_status({}));
    out.push(state('game_overlay', 'Game overlay', g ? g.prefs.enabled : null, !g || g.prefs.design ? null : 'Choose an overlay in the app first', !g?.reason ? null : GAME_OVERLAY_FAILED.includes(g.reason) ? 'failed' : 'waiting'));
    const o = await read1(() => h.overlay_status({}));
    if (!o || o.available) out.push(state('stream_overlay', 'Stream overlay', o ? o.enabled : null, null, !o || (o.state === 'listening' && !o.no_channel) ? null : o.state === 'port_in_use' || o.state === 'failed' ? 'failed' : 'waiting'));
    const l = await read1(() => h.plugins_list({}));
    const r = await read1(() => h.relay_status({}));
    if (!r || r.available) out.push(state('relay', 'Relay sharing', r ? r.plugin && r.settings.enabled : null, !r || r.plugin ? null : relayPluginOff(l), r && relayPhase(r)));
    for (const [id, plugin] of Object.entries(PLUGIN) as [AppSwitchId, string][]) {
      if (!l || l.error) {
        out.push(state(id, SWITCH_LABEL[id], null));
        continue;
      }
      const p = l.plugins.find((x) => x.id === plugin && !x.package);
      if (!p) continue;
      const st = p.state.state;
      if (p.enabled && st === 'running') ran.add(id);
      const s = state(id, p.name, p.enabled, st === 'unavailable' ? 'Not available on this PC' : null, st === 'running' ? null : st === 'failed' || st === 'unavailable' ? 'failed' : 'waiting');
      out.push({ ...s, asks: s.asks || !ran.has(id) });
    }
    return out;
  }
  const handlers: { [K in keyof AppSwitchCommandMap]: (a: AppSwitchCommandMap[K][0]) => Promise<AppSwitchCommandMap[K][1]> } = {
    app_switches_get: async () => ({ switches: await read() }),
    app_switch_set: async ({ req: { id, on } }) => {
      if (!IDS.includes(id)) fail('invalid', 'That is not a switch of the app.');
      const now = (await read()).find((s) => s.id === id) ?? fail('invalid', 'This version of the app does not have that switch.');
      const asked = async () => {
        for (const f of asks) f({ id, on });
        return { outcome: 'asked' as const, switches: await read() };
      };
      if (now.on !== on) {
        if (now.reason) fail('invalid', `${now.name}: ${now.reason}.`);
        if (on && now.asks) return asked();
        if (id === 'telemetry') {
          const t = await h.telemetry_status({});
          const c = t.channels.find((x) => x.offered);
          if (!on) await h.telemetry_stop({});
          else if (c) await h.telemetry_start({ req: { install: c.install, channel: c.channel } });
        } else if (id === 'alert_sounds') {
          const s = (await h.telemetry_alerts({})).settings.sounds;
          await h.telemetry_alerts_mute({ req: on ? { muted: false, critical_only: s.critical_only } : { muted: true } });
        } else if (id === 'game_overlay') await h.game_overlay_set({ req: { enabled: on } });
        else if (id === 'stream_overlay') await h.overlay_configure({ req: { enabled: on, port: (await h.overlay_status({})).port } });
        else if (id === 'relay') {
          await h.set_relay_settings({ req: { settings: { ...(await h.relay_status({})).settings, enabled: false }, password: null } });
        } else {
          const r = await h.plugin_set_enabled({ req: { id: PLUGIN[id]!, enabled: on, confirm: !on } });
          if (r.outcome === 'needs_confirm' || r.outcome === 'needs_setup') return asked();
          if (r.outcome === 'refused') fail('invalid', `${now.name} did not change. Look at it in the app on the PC.`);
        }
      }
      return { outcome: 'done', switches: await read() };
    },
  };
  return { handlers, onAsk: (cb: (a: AppSwitchAsk) => void) => (asks.add(cb), () => void asks.delete(cb)) };
}
