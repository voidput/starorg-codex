/**
 * The Plugins list in the app window, one copy for every part that asks whether a plugin is on:
 * PluginOff (components/common/PluginOff.svelte), the sidebar, the Sharing pages, Settings >
 * Add-ons > Plugins. Read once (`ensure`), then kept by the host's `plugins` event and by the
 * answers of the switches.
 *
 * `phase(id)` is what a page asks. It says `loading` until the list has been read, and a page
 * draws nothing for the plugin then: a part never shows as on and goes away a moment later.
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { pluginsApi, type PluginInfo, type PluginList } from '@/lib/contract/plugins';
import { optionOn, pluginPhase, settingsBehind, type PluginPhase } from '@/lib/plugins';
import { app } from './app.svelte';

class PluginsState {
  list = $state.raw<PluginList | null>(null);
  /** The list could not be read: pages then show their parts as they are. */
  failed = $state(false);
  error = $state<string | null>(null);
  readonly rows = $derived<PluginInfo[]>(Array.isArray(this.list?.plugins) ? this.list.plugins : []);

  private first: Promise<void> | null = null;
  /** Goes up with every list taken, so an answer that was overtaken is dropped. */
  private seq = 0;

  /** Read the list once and follow its changes; resolves when the first answer is in. */
  ensure(): Promise<void> {
    if (!this.first) {
      this.first = this.load();
      void getTransport()
        .then((t) => t.onPlugins((l) => this.take(l)))
        .catch(() => {});
    }
    return this.first;
  }

  /**
   * A newer list, from an event or a switch's answer. A switch that is a setting moved by the
   * host (Dumper's Repo: `network.dumpers`) reads the settings again, so a later settings save
   * does not send the old value back.
   */
  take(l: PluginList): void {
    this.seq++;
    this.list = l;
    this.failed = false;
    if (settingsBehind(l, app.settings)) void app.loadSettings();
  }

  async load(): Promise<void> {
    const at = this.seq;
    try {
      const l = await pluginsApi.list();
      if (at === this.seq) this.take(l);
    } catch (e) {
      this.error = toContractError(e).message;
      if (!this.list) this.failed = true;
    }
  }

  phase(id: string): PluginPhase {
    return pluginPhase(this.list, id, this.failed);
  }

  /** One of a plugin's options; false while the list is not read or the plugin is off. */
  option(id: string, key: string): boolean {
    return optionOn(this.list, id, key);
  }
}

export const plugins = new PluginsState();
