/**
 * Whether the parts that need something can be offered now, in the app window
 * (lib/designer/partConditions.ts), from the Plugins list (stores/plugins.svelte.ts, kept by its
 * `plugins` event). Nothing of its own is read or kept: `ensure` only makes sure that store is read
 * and listening.
 */
import { NAV_PLUGIN } from '@/lib/plugins';
import { metFrom, navigationOn, type NeedFacts, type NeedsMet } from '@/lib/designer/partConditions';
import { plugins } from './plugins.svelte';

class PartNeedsState {
  readonly facts = $derived<NeedFacts>({ navigation: navigationOn(plugins.phase(NAV_PLUGIN)) });
  readonly met = $derived<NeedsMet>(metFrom(this.facts));

  /** The store read and listening; resolves once it answered (or failed). */
  ensure(): Promise<void> {
    return Promise.resolve(plugins.ensure()).then(
      () => undefined,
      () => undefined,
    );
  }
}

export const partNeeds = new PartNeedsState();
