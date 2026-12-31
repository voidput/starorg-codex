/**
 * Sandboxed plugins in the app window (docs/plans/specs/plugin-sandbox.md, section 13): the open
 * review, the user's own keys, the data of removed plugins, and one way to run every command
 * about a package. Nothing here is read or drawn in a build without them (`packagesHere`).
 *
 * The backend asks what needs a yes in a system dialog inside the command. A "no" there is the
 * code `cancelled`: nothing went wrong, so it is said quietly and never as an error.
 */
import { tick } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { toContractError } from '@/lib/contract/client';
import { pluginsApi, type PluginKeptItem, type PluginList, type PluginLogPick, type PluginReview, type PrivateKeys } from '@/lib/contract/plugins';
import { packagesHere, privateHere, privateOf } from '@/lib/pluginPackages';
import { relaySlotBuild } from '@/lib/relayslot';
import { settingsNav } from '@/lib/settingsNav.svelte';
import { app } from './app.svelte';
import { plugins } from './plugins.svelte';
import { relay } from './relay.svelte';
import { relaySlot } from './relaySlot.svelte';
import { toast } from './toast.svelte';

export type Ran = 'done' | 'cancelled' | 'failed';

class PluginPackages {
  /** What waits for a yes or no; its dialog is PluginReviewDialog.svelte. */
  review = $state.raw<PluginReview | null>(null);
  keys = $state.raw<PrivateKeys | null>(null);
  kept = $state.raw<PluginKeptItem[]>([]);
  /** What is on its way, by a name of the caller's. */
  readonly busy = new SvelteSet<string>();
  /** The last refusal and what it was about. */
  error = $state.raw<{ about: string; text: string } | null>(null);
  readonly here = $derived(packagesHere(plugins.list));
  readonly private = $derived(privateHere(plugins.rows, this.keys));

  private seq = 0;

  /** The keys and the kept data again; run with every new list. */
  async load(): Promise<void> {
    if (!this.here) return;
    const mine = ++this.seq;
    const [keys, kept] = await Promise.all([
      // Refused in a build that takes no private plugins.
      pluginsApi.privateKeys().catch(() => null),
      pluginsApi.keptData().then((d) => (Array.isArray(d.items) ? d.items : []), () => []),
    ]);
    if (mine !== this.seq) return;
    this.keys = keys;
    this.kept = kept;
  }

  /** "my key" for a private row; null for any other. */
  label(id: string): string | null {
    return privateOf(this.keys, id).label;
  }

  errorOf(about: string): string | null {
    return this.error?.about === about ? this.error.text : null;
  }

  /** Runs one command. `about` names it for `busy` and `errorOf`; `no` is said after a "Cancel". */
  async run(about: string, ask: () => Promise<PluginList | void>, no = 'Nothing was changed.'): Promise<Ran> {
    if (this.busy.has(about)) return 'cancelled';
    const from = document.activeElement;
    this.busy.add(about);
    this.error = null;
    try {
      const list = await ask();
      if (list) await this.take(list);
      return 'done';
    } catch (e) {
      const { code, message } = toContractError(e);
      if (code === 'cancelled') {
        toast('info', no);
        return 'cancelled';
      }
      this.error = { about, text: message };
      await plugins.load();
      return 'failed';
    } finally {
      this.busy.delete(about);
      void this.keepFocus(from);
    }
  }

  /** The new list. The relay's page and a join link that waited for its plugin follow it. */
  private async take(list: PluginList): Promise<void> {
    plugins.take(list);
    if (!relaySlotBuild(list)) return;
    await relay.load(true);
    await relaySlot.load();
    await relay.linkAgain();
  }

  /** A button is off while its command runs, which drops the keyboard's place: back to it. */
  private async keepFocus(from: Element | null): Promise<void> {
    await tick();
    if (document.activeElement && document.activeElement !== document.body) return;
    if (from instanceof HTMLElement && from.isConnected) from.focus({ preventScroll: true });
  }

  /** The system's file dialog, then the review. */
  fromFile(about: string): Promise<Ran> {
    return this.run(about, async () => {
      this.review = await pluginsApi.reviewFile();
    });
  }

  /** The official list's newest version, then the review. `say`: asked where a refusal has no place to show. */
  async fromIndex(id: string, say = false): Promise<Ran> {
    const ran = await this.run(id, async () => {
      this.review = await pluginsApi.reviewIndex(id);
    });
    if (say && ran === 'failed') toast('error', 'The plugin was not installed', this.errorOf(id));
    return ran;
  }

  /** The review was closed without a yes. */
  drop(): void {
    const r = this.review;
    this.review = null;
    if (r) void pluginsApi.cancelReview(r.ticket).catch(() => {});
  }

  /** The user's yes. A review is answered once: whatever comes back, it is over. */
  async install(log?: PluginLogPick): Promise<Ran> {
    const r = this.review;
    if (!r) return 'failed';
    const ran = await this.run('install', () => pluginsApi.install(r.ticket, log), 'Nothing was installed.');
    if (ran === 'cancelled') this.review = null;
    if (ran !== 'done') return ran;
    this.review = null;
    // It can be asked for on the relay's page too: the user stays there.
    if (app.screen === 'settings') settingsNav.openPlugin(r.id);
    const on = plugins.rows.find((p) => p.id === r.id)?.enabled;
    toast('success', r.previous ? `${r.name} is updated to version ${r.version}` : `${r.name} is installed`, on ? null : 'It is off. Turn it on with its switch.');
    return ran;
  }
}

export const pluginPackages = new PluginPackages();
