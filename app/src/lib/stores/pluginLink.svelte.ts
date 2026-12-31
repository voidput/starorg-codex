/**
 * The question of a plugin link (`starorg-codex://plugin/...`), shown by PluginLinkDialog.svelte.
 * Nothing is done before the user's press, except showing the page of a plugin whose link the
 * user allowed for good.
 */
import { toContractError } from '@/lib/contract/client';
import type { PluginLinkAnswer, PluginLinkPending } from '@/lib/contract/pluginlinks';
import { pluginLinksApi } from '@/lib/contract/pluginlinks';
import { linkQuestion, type PluginLinkAsked } from '@/lib/pluginLinks';
import { pluginAnchor } from '@/lib/plugins';
import { app } from './app.svelte';
import { toast } from './toast.svelte';

class PluginLinkStore {
  asked = $state.raw<PluginLinkAsked>({ question: null, busy: false, error: null });
  question = $derived(this.asked.question);

  #desk = linkQuestion(
    (ticket, answer) =>
      pluginLinksApi.answer(ticket, answer).catch((e) => {
        throw new Error(toContractError(e).message);
      }),
    (s) => (this.asked = s),
  );

  take(l: PluginLinkPending): void {
    if (l.t === 'ask' || l.t === 'off') this.#desk.take(l);
    else if (l.t === 'page') this.show(l.id);
    // The same words whatever was wrong with it, and nothing of its text.
    else toast('info', 'A plugin link was ignored', 'Nothing was done. Activity says why.');
  }

  /** The plugin's own page. */
  show(id: string): void {
    app.settingsSection = pluginAnchor(id);
    app.go('settings');
  }

  /** When a yes did not work, the question stays, with the reason in `asked.error`. */
  async answer(answer: PluginLinkAnswer): Promise<void> {
    const q = this.question;
    if (!q) return;
    const done = await this.#desk.answer(q.ticket, answer);
    if (done?.page) this.show(done.page);
    else if (done && q.t === 'ask') toast('success', `${q.plugin} got the link`);
  }

  /** From the "it is off" question, by the user's press. */
  async showOff(): Promise<void> {
    const q = this.question;
    await this.answer('cancel');
    if (q) this.show(q.id);
  }
}

export const pluginLink = new PluginLinkStore();
