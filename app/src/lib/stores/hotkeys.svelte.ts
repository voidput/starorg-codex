/**
 * The app's global keys in the main window (docs/plans/specs/hotkeys.md): their state for the card,
 * and the two actions this window carries out. Showing and hiding the overlay never comes here: the
 * host does it by itself.
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { hotkeysApi, type HotkeyAction, type HotkeysChange, type HotkeysStatus } from '@/lib/contract/hotkeys';
import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';

class HotkeysState {
  status = $state.raw<HotkeysStatus | null>(null);
  /** The last refused change in words; cleared by the next one. */
  error = $state<string | null>(null);

  #asked = false;
  /** Goes up with every status taken: an answer that was overtaken is asked for again. */
  #seq = 0;

  ensure(): void {
    if (this.#asked) return;
    this.#asked = true;
    void getTransport()
      .then((t) => Promise.all([t.onHotkeys((s) => this.#take(s)), t.onHotkey((a) => this.#run(a))]))
      .catch(() => {})
      .then(() => this.read());
  }

  #take(s: HotkeysStatus): void {
    this.#seq++;
    this.status = s;
  }
  #run(a: HotkeyAction): void {
    if (a === 'overlay-build') void gameOverlay.buildChosen();
    else if (a === 'overlay-editor') void gameOverlay.editChosen();
  }

  async #ask(p: Promise<HotkeysStatus>): Promise<boolean> {
    const n = this.#seq;
    this.error = null;
    try {
      const s = await p;
      if (n === this.#seq) this.#take(s);
      else void this.read();
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }
  read(): Promise<boolean> {
    return this.#ask(hotkeysApi.status());
  }
  set(req: HotkeysChange): Promise<boolean> {
    return this.#ask(hotkeysApi.set(req));
  }
  configure(): Promise<boolean> {
    return this.#ask(hotkeysApi.configure());
  }
}

export const hotkeys = new HotkeysState();
