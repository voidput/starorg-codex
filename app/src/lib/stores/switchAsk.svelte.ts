/**
 * The question of an app switch pressed in a cockpit (lib/switchAsk.ts), in the main window: Rust
 * changed nothing and brought this window to the front. Drawn once by
 * components/shell/SwitchAskDialog.svelte. Only its "Turn on" turns anything on.
 */
import { SWITCH_PLUGIN } from '@/lib/designer/appSwitch';
import type { AppSwitchAsk } from '@/lib/contract/appSwitches';
import { overlayApi } from '@/lib/contract/overlay';
import { telemetryApi } from '@/lib/contract/telemetry';
import { BRIDGE_PLUGIN, type ConfirmText } from '@/lib/plugins';
import { settingsNav } from '@/lib/settingsNav.svelte';
import { switchAsk } from '@/lib/switchAsk';
import { app } from './app.svelte';
import { overlay } from './overlay.svelte';
import { plugins } from './plugins.svelte';
import { pluginSwitch } from './pluginSwitch.svelte';
import { relay } from './relay.svelte';

class SwitchAsk {
  ask = $state.raw<{ text: ConfirmText; run: () => Promise<string | null> } | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  /** Goes up with each question: a slower older one is dropped. */
  #seq = 0;

  open = async ({ id, on }: AppSwitchAsk): Promise<void> => {
    const n = ++this.#seq;
    // Off is never asked for.
    if (!on || this.busy) return;
    if (id === 'relay') return relay.askStart();
    this.error = null;
    if (id === 'stream_overlay') {
      const s = await overlay.refresh();
      if (n !== this.#seq || !s?.available || s.enabled) return;
      app.go('share-overlay');
      this.ask = { text: switchAsk(id), run: async () => ((await overlay.run(overlayApi.configure(true, s.port))) ? null : overlay.error) };
      return;
    }
    const plugin = SWITCH_PLUGIN[id];
    if (!plugin) return;
    // As it is now: a list from before the press may still say on.
    await plugins.ensure();
    await plugins.load();
    const p = plugins.rows.find((x) => x.id === plugin);
    if (n !== this.#seq || !p || p.enabled) return;
    const keys = plugin === BRIDGE_PLUGIN ? await telemetryApi.bridgeStatus().then((s) => s.triggers.allow_triggers, () => null) : false;
    if (n !== this.#seq) return;
    app.go('settings');
    settingsNav.openPlugin(plugin);
    this.ask = {
      text: switchAsk(id, { name: p.name, description: p.description, keys }),
      run: async () => {
        await pluginSwitch.set(p, true);
        return pluginSwitch.error;
      },
    };
  };

  close = (): void => {
    if (!this.busy) this.ask = null;
  };

  async yes(): Promise<void> {
    const now = this.ask;
    if (!now || this.busy) return;
    this.busy = true;
    try {
      this.error = await now.run();
    } finally {
      this.busy = false;
    }
    if (this.error === null) this.ask = null;
  }
}

export const switchAsks = new SwitchAsk();
