/**
 * Installing, updating and removing a plugin that comes as a package, one way for its row, its page,
 * the relay's page and a join link that needs it. The questions are drawn once by
 * components/settings/plugins/PackageDialogs.svelte (App.svelte). The backend checks everything and
 * may ask again in a system dialog of its own; a "no" there (code `cancelled`) is no error.
 *
 * A review waits in the backend for one answer: it is cancelled when its dialog closes.
 */
import { toContractError } from '@/lib/contract/client';
import { pluginsApi, type PluginInfo, type PluginList, type PluginLogPick, type PluginReview, type PluginSavedAnswer } from '@/lib/contract/plugins';
import { RELAY_PLUGIN } from '@/lib/plugins';
import { plugins } from './plugins.svelte';
import { relay } from './relay.svelte';
import { relaySlot } from './relaySlot.svelte';
import { toast } from './toast.svelte';

/** The install question: reading the official list, what was found, or why not. */
export interface Installing {
  /** Null: from a file. */
  id: string | null;
  name: string;
  review: PluginReview | null;
  error: string | null;
}

class PluginPackagesState {
  installing = $state.raw<Installing | null>(null);
  /** The plugin whose removal is asked about. */
  removing = $state.raw<PluginInfo | null>(null);
  busy = $state(false);
  /** Why the last remove, repair or "remove all" did not happen; shown where it was asked. */
  error = $state<string | null>(null);
  /** One more with every opened or closed question: a late review for an older one is dropped. */
  #run = 0;

  /** Read the newest version from the official list and ask. Asked only by a press of Install or Update. */
  async start(id: string): Promise<void> {
    if (this.busy) return;
    const name = plugins.rows.find((p) => p.id === id)?.name ?? id;
    await this.#ask({ id, name, review: null, error: null }, () => pluginsApi.reviewIndex(id));
  }

  /** "Install from a file...": the system's own dialog picks it. */
  async fromFile(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      const review = await pluginsApi.reviewFile();
      if (review) this.installing = { id: review.id, name: review.name, review, error: null };
    } catch (e) {
      const c = toContractError(e);
      if (c.code !== 'cancelled') this.error = c.message;
    } finally {
      this.busy = false;
    }
  }

  async #ask(first: Installing, read: () => Promise<PluginReview>): Promise<void> {
    const run = ++this.#run;
    this.error = null;
    this.installing = first;
    try {
      const review = await read();
      if (run !== this.#run) {
        void pluginsApi.cancelReview(review.ticket).catch(() => undefined);
        return;
      }
      this.installing = { ...first, name: review.name, review };
    } catch (e) {
      if (run !== this.#run) return;
      const c = toContractError(e);
      this.installing = c.code === 'cancelled' ? null : { ...first, error: c.message };
    }
  }

  cancel(): void {
    if (this.busy) return;
    this.#run++;
    const r = this.installing?.review;
    this.installing = null;
    if (r) void pluginsApi.cancelReview(r.ticket).catch(() => undefined);
  }

  async install(log?: PluginLogPick): Promise<void> {
    const at = this.installing;
    if (!at?.review || this.busy) return;
    this.busy = true;
    try {
      const list = await pluginsApi.install(at.review.ticket, log);
      this.#run++;
      this.installing = null;
      await this.#changed(list, at.review.id);
      const update = !!at.review.previous;
      const on = list.plugins.find((p) => p.id === at.review!.id)?.enabled;
      toast('success', update ? `${at.name} updated` : `${at.name} installed`, on ? `Version ${at.review.version}.` : `Version ${at.review.version}. It is off until you turn it on under Settings, Add-ons, Plugins.`);
    } catch (e) {
      const c = toContractError(e);
      // One answer for each review, also a refused one: ask for a new one.
      this.installing = c.code === 'cancelled' ? null : { ...at, review: null, error: c.message };
      await plugins.load();
    } finally {
      this.busy = false;
    }
  }

  askRemove(p: PluginInfo): void {
    this.error = null;
    this.removing = p;
  }

  /** `forget`: the relay address and room go too (the relay only). */
  async remove(saved: PluginSavedAnswer, forget = false): Promise<void> {
    const p = this.removing;
    if (!p || this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      const list = await pluginsApi.uninstall(p.id, saved);
      await this.#changed(list, p.id);
      this.removing = null;
      toast('success', `${p.name} removed`);
      if (forget && p.id === RELAY_PLUGIN) await relaySlot.answer('forget_address');
    } catch (e) {
      const c = toContractError(e);
      if (c.code !== 'cancelled') this.error = c.message;
      await plugins.load();
    } finally {
      this.busy = false;
    }
  }

  /** The list of installed plugins does not read; the backend asks first. */
  removeAll(): Promise<void> {
    return this.#repair(() => pluginsApi.removeAll(), 'All sandboxed plugins removed');
  }

  /** The stop list is damaged; the backend asks first, then reads a fresh one. */
  repairStopList(): Promise<void> {
    return this.#repair(() => pluginsApi.repairStopList(), 'Plugin block list repaired');
  }

  async #repair(run: () => Promise<PluginList>, done: string): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      await this.#changed(await run(), RELAY_PLUGIN);
      toast('success', done);
    } catch (e) {
      const c = toContractError(e);
      if (c.code !== 'cancelled') this.error = c.message;
    } finally {
      this.busy = false;
    }
  }

  async #changed(list: PluginList, id: string): Promise<void> {
    plugins.take(list);
    if (id !== RELAY_PLUGIN) return;
    await relay.load(true);
    await relaySlot.load();
    await relay.linkAgain();
  }
}

export const pluginPackages = new PluginPackagesState();
