/**
 * Switching a plugin on or off, one way for its row in the list and its own page
 * (Settings > Add-ons > Plugins). The questions it asks first are drawn once by
 * components/settings/plugins/PluginConfirms.svelte:
 * - off, while others that are on need it: what else pauses (`needs_confirm`);
 * - on, while the one it needs is off: the switch is saved, then the way to that one;
 * - the relay: what is missing opens its setup, else what will be sent is asked first;
 * - the local MCP server: how much memory its workers can take.
 * Live telemetry is never one click: switching it on opens its Connection section (`settingUp`).
 */
import { SvelteSet } from 'svelte/reactivity';
import { toContractError } from '@/lib/contract/client';
import { pluginsApi, type PluginInfo } from '@/lib/contract/plugins';
import { MCP_PLUGIN, RELAY_PLUGIN, offProvider, pauseConfirm, providerConfirm, type ConfirmText } from '@/lib/plugins';
import { setupBlock } from '@/lib/relay';
import { startConfirm } from '@/lib/relayplugin';
import { settingsNav } from '@/lib/settingsNav.svelte';
import { plugins } from './plugins.svelte';
import { relay } from './relay.svelte';

export interface Confirm {
  text: ConfirmText;
  run: () => Promise<void>;
}

class PluginSwitch {
  /** Plugins whose switch or retry is on its way: two can wait at once. */
  readonly busy = new SvelteSet<string>();
  error = $state<string | null>(null);
  confirm = $state.raw<Confirm | null>(null);
  /** The memory question of the local MCP server is open. */
  mcpAsk = $state(false);
  /** The open confirm is the relay's: its answer takes the button that opened it away. */
  relayAsked = false;
  /** A plugin that is off and is being set up: its own page shows the settings it needs first. */
  settingUp = $state<string | null>(null);

  private async askRelay(p: PluginInfo): Promise<void> {
    const s = await relay.load(true);
    if (!s || setupBlock(s.blocked_by)) relay.openWizard('missing');
    else {
      this.relayAsked = true;
      this.confirm = { text: startConfirm(s), run: () => this.set(p, true, true) };
    }
  }

  async set(p: PluginInfo, on: boolean, ok = false): Promise<void> {
    if (on && !ok && p.id === MCP_PLUGIN) {
      this.mcpAsk = true;
      return;
    }
    this.busy.add(p.id);
    this.error = null;
    try {
      if (on && !ok && p.id === RELAY_PLUGIN) return await this.askRelay(p);
      const r = await pluginsApi.setEnabled(p.id, on, ok);
      plugins.take(r.list);
      if (this.settingUp === p.id) this.settingUp = null;
      if (r.outcome === 'needs_confirm') {
        this.confirm = { text: pauseConfirm(p, r.pauses), run: () => this.set(p, false, true) };
      } else if (r.outcome === 'needs_setup') {
        if (p.id === RELAY_PLUGIN) relay.openWizard('missing');
        else {
          settingsNav.openPlugin(p.id);
          this.settingUp = p.id;
        }
      } else if (r.outcome === 'refused') {
        this.error = r.message;
      } else if (on) {
        const now = r.list.plugins.find((x) => x.id === p.id);
        const provider = now ? offProvider(now, r.list) : null;
        if (now && provider) this.confirm = { text: providerConfirm(now, provider), run: async () => settingsNav.openPlugin(provider.id) };
      }
    } catch (e) {
      const why = toContractError(e).message;
      await plugins.load();
      this.error = why;
    } finally {
      this.busy.delete(p.id);
    }
  }

  async retry(p: PluginInfo): Promise<void> {
    this.busy.add(p.id);
    this.error = null;
    try {
      plugins.take(await pluginsApi.retry(p.id));
    } catch (e) {
      this.error = toContractError(e).message;
    } finally {
      this.busy.delete(p.id);
    }
  }
}

export const pluginSwitch = new PluginSwitch();
