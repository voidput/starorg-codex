/**
 * The game overlay's state in the app window (docs/plans/specs/game-overlay.md), one copy for its
 * page, the Designer's "Show in game", the Live telemetry page's quick settings and the sidebar.
 * Read once (`ensure`), then kept by the host's own event and the answers of the changes.
 *
 * Arrange on screen starts here and nowhere else (`arrange`, from the player's button), and what
 * was arranged is saved here: the overlay's window only hands it over (lib/designer/arrangeSave.ts).
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { gameOverlayApi, type ArrangeOutcome, type GameOverlayArrangeMessage, type GameOverlayPatch, type GameOverlayStatus } from '@/lib/contract/gameOverlay';
import { overlayApi } from '@/lib/contract/overlay';
import { saveArrangement, type ArrangeSaveRequest, type ArrangeStarted } from '@/lib/designer/arrangeSave';
import { arrangeKit } from '@/lib/designer/overlayArrange';
import { isOverlaySlot, type OverlayDesign } from '@/lib/designer/overlayDesigns';
import { designer } from '@/lib/designer/store.svelte';
import { arrangeEnded } from '@/lib/gameOverlayCard';
import { toast } from '@/lib/stores/toast.svelte';

class GameOverlayState {
  status = $state.raw<GameOverlayStatus | null>(null);
  /** The last refused change in words; cleared by the next one. */
  error = $state<string | null>(null);
  readonly on = $derived(this.status?.prefs.enabled ?? false);

  #asked = false;
  /** Goes up with every status taken: an answer that was overtaken is dropped. */
  #seq = 0;
  #started: ArrangeStarted | null = null;
  /** The design a kept arrangement was made from: a change since then is a conflict, not lost. */
  #kept: { slot: string; base: OverlayDesign } | null = null;

  ensure(): void {
    if (this.#asked) return;
    this.#asked = true;
    void getTransport()
      .then((t) => Promise.all([t.onGameOverlay((s) => this.#take(s)), t.onGameOverlayArrange((m) => this.#hear(m))]))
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

  /** Arrange on screen: only from the player's own button. Goes on with what was not saved, if any. */
  async arrange(slot: string): Promise<boolean> {
    this.error = null;
    try {
      designer.ensure();
      if (!designer.loaded) await designer.load();
      const d = isOverlaySlot(slot) ? designer.data.overlayDesigns[slot] : undefined;
      if (!d) throw new Error('There is no overlay in that place.');
      // When it cannot be asked, the bar warns rather than stays silent.
      const inObs = await overlayApi.status().then((o) => o.enabled, () => true);
      const resume = this.status?.arrange_draft === slot;
      const kit = arrangeKit(d, { own: designer.data.panels, panels: designer.panels, looks: designer.looks, packs: designer.packItems }, inObs);
      const s = await gameOverlayApi.arrange(slot, kit, resume);
      if (s.arrange) this.#started = { session: s.arrange.session, slot, base: resume && this.#kept?.slot === slot ? this.#kept.base : d };
      this.#take(s);
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }
  stopArranging(): Promise<boolean> {
    return this.#run(gameOverlayApi.arrangeStop());
  }

  #hear(m: GameOverlayArrangeMessage): void {
    if (m.kind === 'save') void this.#save(m.data);
    else if (m.kind === 'ended') {
      const { slot, why, draft } = m.data;
      this.#kept = draft && this.#started?.slot === slot ? { slot, base: this.#started.base } : null;
      this.#started = null;
      const text = arrangeEnded(why, draft);
      const name = designer.overlays.find((d) => d.id === slot)?.name ?? 'The overlay';
      if (text) toast(draft || why === 'esc' ? 'info' : 'warning', `${name}: arranging ended`, text, draft ? { label: 'Continue', run: () => void this.#again(slot) } : undefined, draft ? null : undefined);
    }
  }
  async #again(slot: string): Promise<void> {
    if (!(await this.arrange(slot))) toast('error', 'Not arranged', this.error);
  }
  async #save(m: ArrangeSaveRequest): Promise<void> {
    let outcome: ArrangeOutcome = { ok: false, why: 'error', message: 'Not saved.' };
    try {
      const r = await saveArrangement(designer, m, this.#started);
      outcome = r.outcome;
      if (outcome.ok) toast('success', `Saved ${r.name}`, r.copied.length ? `Copied into yours: ${r.copied.join(', ')}.` : 'It shows over the game as you placed it.');
    } finally {
      await gameOverlayApi.arrangeSaved(m.session, outcome).catch((e: unknown) => console.error('the arrangement was not answered:', e));
    }
  }
}

export const gameOverlay = new GameOverlayState();
