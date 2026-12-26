/**
 * The game overlay's state in the app window (docs/plans/specs/game-overlay.md), one copy for its
 * page, the Designer's "Show in game", the Live telemetry page's quick settings and the sidebar.
 * Read once (`ensure`), then kept by the host's own event and the answers of the changes.
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { gameOverlayApi, type GameOverlayPatch, type GameOverlayStatus } from '@/lib/contract/gameOverlay';

class GameOverlayState {
  status = $state.raw<GameOverlayStatus | null>(null);
  /** The last refused change in words; cleared by the next one. */
  error = $state<string | null>(null);
  readonly on = $derived(this.status?.prefs.enabled ?? false);

  #asked = false;
  /** Goes up with every status taken: an answer that was overtaken is dropped. */
  #seq = 0;

  ensure(): void {
    if (this.#asked) return;
    this.#asked = true;
    void getTransport()
      .then((t) => t.onGameOverlay((s) => this.#take(s)))
      .catch(() => {});
    void this.read();
  }

  #take(s: GameOverlayStatus): void {
    this.#seq++;
    this.status = s;
  }

  /** Asked again: a library installed meanwhile, or another monitor, counts at once. */
  async read(): Promise<void> {
    const n = this.#seq;
    try {
      const s = await gameOverlayApi.status();
      if (n === this.#seq) this.#take(s);
    } catch {
      /* what was read stays */
    }
  }

  async #run(p: Promise<GameOverlayStatus>): Promise<boolean> {
    this.error = null;
    try {
      this.#take(await p);
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }

  set(patch: GameOverlayPatch): Promise<boolean> {
    return this.#run(gameOverlayApi.set(patch));
  }
  preview(): Promise<boolean> {
    return this.#run(gameOverlayApi.preview());
  }
  hide(hidden: boolean): Promise<boolean> {
    return this.#run(gameOverlayApi.hide(hidden));
  }
  retry(): Promise<boolean> {
    return this.#run(gameOverlayApi.retry());
  }
  rule(install: boolean): Promise<boolean> {
    return this.#run(gameOverlayApi.rule(install));
  }

  /** "Show in game": this overlay, the switch on, and a Preview so it is seen at once. */
  async showInGame(slot: string): Promise<boolean> {
    return (await this.set({ design: slot, enabled: true })) && (await this.preview());
  }
}

export const gameOverlay = new GameOverlayState();
