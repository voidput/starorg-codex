/**
 * The question of a plugin link (`starorg-codex://plugin/...`), shown by PluginLinkDialog.svelte.
 * Nothing is done before the user's press, except showing the page of a plugin whose link the
 * user allowed for good.
 */
import type { PluginLinkAnswer, PluginLinkAsk, PluginLinkOff, PluginLinkPending } from '@/lib/contract/pluginlinks';
import { pluginLinksApi } from '@/lib/contract/pluginlinks';
import { pluginAnchor } from '@/lib/plugins';
import { app } from './app.svelte';
import { toast } from './toast.svelte';

class PluginLinkStore {
  question = $state.raw<PluginLinkAsk | PluginLinkOff | null>(null);

  take(l: PluginLinkPending): void {
    if (l.t === 'ask' || l.t === 'off') this.question = l;
    else if (l.t === 'page') this.show(l.id);
    // The same words whatever was wrong with it, and nothing of its text.
    else toast('info', 'A plugin link was ignored', 'Nothing was done. Activity says why.');
  }

  /** The plugin's own page. */
  show(id: string): void {
    app.settingsSection = pluginAnchor(id);
    app.go('settings');
  }

  /** Throws the reason when it did not work; the question then stays. */
  async answer(answer: PluginLinkAnswer): Promise<void> {
    const q = this.question;
    if (!q) return;
    if (answer === 'cancel') {
      this.question = null;
      // Over anyway: at the latest after 10 minutes.
      await pluginLinksApi.answer(q.ticket, answer).catch(() => {});
      return;
    }
    const { page } = await pluginLinksApi.answer(q.ticket, answer);
    if (this.question === q) this.question = null;
    if (page) this.show(page);
    else if (q.t === 'ask') toast('success', `${q.plugin} got the link`);
  }

  /** From the "it is off" question, by the user's press. */
  async showOff(): Promise<void> {
    const q = this.question;
    await this.answer('cancel');
    if (q) this.show(q.id);
  }
}

export const pluginLink = new PluginLinkStore();
