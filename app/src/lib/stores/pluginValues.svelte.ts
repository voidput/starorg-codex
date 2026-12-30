/**
 * What live values the installed plugins declare (`plugin_values`,
 * docs/plans/specs/plugin-sandbox.md 22.11), one copy for a window, for lib/designer/pluginValues.ts.
 * Read when the first panel or designer page needs it, and again when what is installed changes
 * (the host's `plugins` event) or the set of values in the signals answer does
 * (lib/stores/signals.svelte.ts). A window that is not served the command keeps none. The logic is
 * lib/designer/pluginFollow.ts.
 */
import { getTransport } from '@/lib/contract/client';
import { pluginsApi, type PluginValueSource } from '@/lib/contract/plugins';
import { SourcesFollow } from '@/lib/designer/pluginFollow';
import { usePluginSources } from '@/lib/designer/pluginValues';

class PluginValues {
  /** Null: not read yet. */
  sources = $state.raw<readonly PluginValueSource[] | null>(null);
  #started = false;
  #follow = new SourcesFollow({
    read: () => pluginsApi.values(),
    took: (v) => (this.sources = v),
    setTimer: (fn, ms) => setTimeout(fn, ms),
  });

  constructor() {
    usePluginSources(() => this.sources);
  }

  /** Read once, then follow the changes (idempotent; lives as long as the window). */
  ensure(): void {
    if (this.#started) return;
    this.#started = true;
    void this.#follow.load();
    void getTransport()
      .then((t) => t.onPlugins((l) => this.#follow.event(l)))
      .catch(() => {});
  }

  /** Another set of values came in the signals answer. */
  changed(): void {
    if (this.#started) this.#follow.ask();
  }
}

export const pluginValues = new PluginValues();
