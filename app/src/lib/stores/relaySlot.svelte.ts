/**
 * What 2.0 to 2.2 left of the relay on this PC, for a build where the relay is a plugin the user
 * installs (docs/plans/specs/relay-plugin.md section 6): the note and "Use your saved relay
 * settings?", each asked once, and "Remove saved relay sign-in". The backend keeps the answers;
 * here is only a copy, read at start and again with each change of the Plugins list.
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { relaySlotApi, type RelaySlot, type RelaySlotAnswer } from '@/lib/contract/relay';
import { relay } from './relay.svelte';
import { toast } from './toast.svelte';

class RelaySlotState {
  facts = $state.raw<RelaySlot | null>(null);
  busy = $state(false);
  /** Why the last answer was not taken: the question stays. */
  error = $state<string | null>(null);
  /** "Remove the saved relay sign-in?" is open. */
  forgetting = $state(false);
  #seq = 0;

  /** The note is due (once). Not while the import question is. */
  note = $derived(!!this.facts?.slot && this.facts.note);
  ask = $derived(this.facts?.slot ? this.facts.import : null);
  savedSignIn = $derived(!!this.facts?.slot && this.facts.saved_sign_in);
  leftInKeyring = $derived(!!this.facts?.slot && this.facts.left_in_keyring);

  async load(): Promise<void> {
    const at = ++this.#seq;
    try {
      const f = await relaySlotApi.slot();
      if (at === this.#seq) this.facts = f;
    } catch {
      /* A build without it: nothing to ask. */
    }
  }

  /** Read now and with each change of the Plugins list (App.svelte, once); returns the stop function. */
  start(): () => void {
    void this.load();
    const off = getTransport().then((t) => t.onPlugins(() => void (this.facts?.slot !== false && this.load())));
    return () => void off.then((f) => f());
  }

  async answer(answer: RelaySlotAnswer): Promise<boolean> {
    if (this.busy) return false;
    this.busy = true;
    this.error = null;
    try {
      const f = await relaySlotApi.answerSlot(answer);
      this.#seq++;
      this.facts = f;
      if (answer === 'use_saved') {
        toast('success', 'Saved relay settings taken over', 'Sharing and See my team are off until you start them.');
        await relay.load(true);
      } else if (answer === 'forget_address') await relay.load(true);
      return true;
    } catch (e) {
      const why = toContractError(e).message;
      if (answer === 'forget_address') toast('error', 'The relay address was not forgotten', why);
      else this.error = why;
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** "Remove saved relay sign-in", after its question. */
  async forgetSaved(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      const f = await relaySlotApi.forgetSaved();
      this.#seq++;
      this.facts = f;
      this.forgetting = false;
      if (f.left_in_keyring) toast('warning', 'The old sign-in is still in the keyring', 'It could not be deleted. The app no longer uses it.');
      else toast('success', 'Saved relay sign-in removed');
    } catch (e) {
      this.error = toContractError(e).message;
    } finally {
      this.busy = false;
      await relay.load(true);
    }
  }
}

export const relaySlot = new RelaySlotState();
