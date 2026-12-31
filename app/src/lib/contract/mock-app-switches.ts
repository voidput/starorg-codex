/**
 * App switches in the browser mock: the rules of contract/app_switches.rs over the mock's own
 * parts, so a switch in a cockpit and the same switch in Settings agree. Pure, node tests
 * (tests/appswitches.test.ts).
 */
import type { AppSwitchAsk, AppSwitchCommandMap, AppSwitchId, AppSwitchState } from './appSwitches';
import type { CommandMap } from './client';
import { SWITCH_PLUGIN } from '../designer/appSwitch.ts';

type Need = 'telemetry_status' | 'telemetry_start' | 'telemetry_stop' | 'telemetry_alerts' | 'telemetry_alerts_mute' | 'game_overlay_status' | 'game_overlay_set' | 'overlay_status' | 'overlay_configure' | 'relay_status' | 'set_relay_settings' | 'plugins_list' | 'plugin_set_enabled';
/** The mock's handlers the switches call. */
export type SwitchParts = { [K in Need]: (a: CommandMap[K][0]) => CommandMap[K][1] | Promise<CommandMap[K][1]> };

const PLUGIN = SWITCH_PLUGIN;
const IDS: readonly AppSwitchId[] = ['telemetry', 'alert_sounds', 'game_overlay', 'stream_overlay', 'relay', ...(Object.keys(PLUGIN) as AppSwitchId[])];

const state = (id: AppSwitchId, name: string, on: boolean, why: string | null = null, asks = false): AppSwitchState => ({ id, name, on, available: on || !why, reason: on ? null : why, asks });

export function createAppSwitchesMock(h: SwitchParts, fail: (code: 'invalid', message: string) => never) {
  const asks = new Set<(a: AppSwitchAsk) => void>();
  async function read(): Promise<AppSwitchState[]> {
    const out: AppSwitchState[] = [];
    const t = await h.telemetry_status({});
    const channel = t.channels.find((c) => c.offered);
    out.push(state('telemetry', 'Live telemetry', !!t.streaming, !t.settings.enabled ? 'Turn on Live telemetry in the app first' : t.replay ? 'A recording is playing' : channel ? null : 'Choose a game channel in the app first'));
    const a = (await h.telemetry_alerts({})).settings;
    out.push(state('alert_sounds', 'Alert sounds', a.notifications === 'in_app_sound' && !a.sounds.muted));
    const g = await h.game_overlay_status({});
    out.push(state('game_overlay', 'Game overlay', g.prefs.enabled, g.prefs.design ? null : 'Choose an overlay in the app first'));
    const o = await h.overlay_status({});
    if (o.available) out.push(state('stream_overlay', 'Stream overlay', o.enabled));
    const r = await h.relay_status({});
    if (r.available) out.push(state('relay', 'Relay sharing', r.plugin && r.settings.enabled, r.plugin ? null : 'Turn on its plugin in the app first', true));
    const plugins = (await h.plugins_list({})).plugins;
    for (const [id, plugin] of Object.entries(PLUGIN) as [AppSwitchId, string][]) {
      const p = plugins.find((x) => x.id === plugin);
      if (p) out.push(state(id, p.name, p.enabled, p.state.state === 'unavailable' ? 'Not available on this PC' : null));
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
          if (on) return asked();
          await h.set_relay_settings({ req: { settings: { ...(await h.relay_status({})).settings, enabled: false }, password: null } });
        } else {
          const r = await h.plugin_set_enabled({ req: { id: PLUGIN[id]!, enabled: on, confirm: false } });
          if (r.outcome === 'needs_confirm' || r.outcome === 'needs_setup') return asked();
          if (r.outcome === 'refused') fail('invalid', `${now.name} did not change. Look at it in the app on the PC.`);
        }
      }
      return { outcome: 'done', switches: await read() };
    },
  };
  return { handlers, onAsk: (cb: (a: AppSwitchAsk) => void) => (asks.add(cb), () => void asks.delete(cb)) };
}
