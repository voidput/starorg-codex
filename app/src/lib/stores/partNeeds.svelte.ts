/**
 * Whether the parts that need something can be offered now, in the app window
 * (lib/designer/partConditions.ts): the relay's status (stores/relay.svelte.ts, kept by its `relay`
 * and `plugins` events) and the Plugins list (stores/plugins.svelte.ts, kept by `plugins`). Nothing of
 * its own is read or kept: `ensure` only makes sure both stores are read and listening.
 */
import { NAV_PLUGIN, RELAY_PLUGIN, notInstalled } from '@/lib/plugins';
import { metFrom, navigationOn, relayFacts, type NeedFacts, type NeedsMet } from '@/lib/designer/partConditions';
import { plugins } from './plugins.svelte';
import { relay } from './relay.svelte';

class PartNeedsState {
  readonly facts = $derived<NeedFacts>({ ...relayFacts(relay.status), navigation: navigationOn(plugins.phase(NAV_PLUGIN)), ...(notInstalled(plugins.list, RELAY_PLUGIN) ? { relay_absent: true as const } : {}) });
  readonly met = $derived<NeedsMet>(metFrom(this.facts));

  /** Both stores read and listening; resolves once both answered (or failed). */
  ensure(): Promise<void> {
    return Promise.all([plugins.ensure(), relay.status ? null : relay.load(true)]).then(
      () => undefined,
      () => undefined,
    );
  }
}

export const partNeeds = new PartNeedsState();
