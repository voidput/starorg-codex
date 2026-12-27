/**
 * Switching a plugin on or off, one way for its row in the list and its own page
 * (Settings > Add-ons > Plugins). The questions it asks first are drawn once by
 * components/settings/plugins/PluginConfirms.svelte:
 * - off, while others that are on need it: what else pauses (`needs_confirm`);
 * - on, while the one it needs is off: the switch is saved, then the way to that one;
 * - the relay off while it shares: that sharing stops and how to start it again;
 * - the local MCP server and Developer tools: how much memory their workers can take; model
 *   exports, an option of Developer tools, the same for an export.
 * Developer tools' switch is Developer mode's: after it, app.settings is read again. Dumper's
 * Repo's is `network.dumpers`: the list taken reads the settings again (stores/plugins).
 * Live telemetry is never one click: switching it on opens its Connection section (`settingUp`).
 */
import { tick } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { toContractError } from '@/lib/contract/client';
import { pluginsApi, type PluginInfo } from '@/lib/contract/plugins';
import { DEVTOOLS_PLUGIN, DUMPERS_PLUGIN, MCP_PLUGIN, RELAY_PLUGIN, offProvider, optionQuestion, pauseConfirm, pluginAnchor, providerConfirm, type ConfirmText } from '@/lib/plugins';
import { offConfirm } from '@/lib/relayplugin';
import { settingsNav } from '@/lib/settingsNav.svelte';
import { app } from './app.svelte';
import { dumpers } from './dumpers.svelte';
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
  /** The memory question of Developer tools is open. */
  devAsk = $state(false);
  /** A plugin that is off and is being set up: its own page shows the settings it needs first. */
  settingUp = $state<string | null>(null);
  /** An option whose question is open (`optionQuestion`): it shows on until answered. */
  optionAsk = $state.raw<{ id: string; key: string } | null>(null);

  /**
   * One of a plugin's options. Turning on an option that has a question (`optionQuestion`)
   * opens it first; `ok` is its answer. Busy per option: `<id>#<key>`.
   */
  async setOption(p: PluginInfo, key: string, on: boolean, ok = false): Promise<void> {
    if (on && !ok && optionQuestion(p.id, key)) {
      this.optionAsk = { id: p.id, key };
      return;
    }
    const k = `${p.id}#${key}`;
    this.busy.add(k);
    this.error = null;
    try {
      plugins.take(await pluginsApi.setOption(p.id, key, on));
    } catch (e) {
      this.error = toContractError(e).message;
      await plugins.load();
    } finally {
      this.busy.delete(k);
    }
  }

  /** One of a plugin's choices; busy as an option is. */
  async setChoice(p: PluginInfo, key: string, value: string): Promise<void> {
    const k = `${p.id}#${key}`;
    this.busy.add(k);
    this.error = null;
    try {
      plugins.take(await pluginsApi.setChoice(p.id, key, value));
    } catch (e) {
      this.error = toContractError(e).message;
      await plugins.load();
    } finally {
      this.busy.delete(k);
    }
  }

  async set(p: PluginInfo, on: boolean, ok = false): Promise<void> {
    if (on && !ok && p.id === MCP_PLUGIN) {
      this.mcpAsk = true;
      return;
    }
    if (on && !ok && p.id === DEVTOOLS_PLUGIN) {
      this.devAsk = true;
      return;
    }
    this.busy.add(p.id);
    this.error = null;
    try {
      if (!on && !ok && p.id === RELAY_PLUGIN) {
        const s = await relay.load(true);
        if (s?.settings.enabled) {
          this.confirm = { text: offConfirm(s), run: () => this.set(p, false, true) };
          return;
        }
      }
      const r = await pluginsApi.setEnabled(p.id, on, ok);
      plugins.take(r.list);
      if (p.id === RELAY_PLUGIN) await relay.load(true);
      // Its switch is a setting (Developer mode): read the settings again. Dumper's Repo's
      // (`network.dumpers`) is read again by `plugins.take` above.
      if (p.id === DEVTOOLS_PLUGIN) await app.loadSettings();
      if (p.id === DUMPERS_PLUGIN && on) void dumpers.load();
      if (this.settingUp === p.id) this.settingUp = null;
      if (r.outcome === 'needs_confirm') {
        this.confirm = { text: pauseConfirm(p, r.pauses), run: () => this.set(p, false, true) };
      } else if (r.outcome === 'needs_setup') {
        settingsNav.openPlugin(p.id);
        this.settingUp = p.id;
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
      void this.keepFocus(p.id);
    }
  }

  /** The switch is off while it works, which drops the keyboard's place: back to it, unless a question or another page took it. */
  private async keepFocus(id: string): Promise<void> {
    await tick();
    if (document.activeElement && document.activeElement !== document.body) return;
    document.getElementById(pluginAnchor(id))?.focus({ preventScroll: true });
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
