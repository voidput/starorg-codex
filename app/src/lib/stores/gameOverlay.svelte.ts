/**
 * The game overlay's state in the app window (docs/plans/specs/game-overlay.md), one copy for its
 * page, the Designer's "Show in game", the Live telemetry page's quick settings and the sidebar.
 * Read once (`ensure`), then kept by the host's own event and the answers of the changes.
 *
 * Build on screen (it was Arrange on screen; the code keeps that name) starts here and nowhere else
 * (`arrange` from the player's button, `buildNew` from New overlay on screen, `buildChosen` from the
 * player's own global key), and what was built is
 * saved here: the overlay's window only hands it over (lib/designer/arrangeSave.ts). Open in editor
 * comes back here too: the editor opens on that overlay.
 */
import { getTransport, toContractError } from '@/lib/contract/client';
import { gameOverlayApi, type ArrangeOutcome, type GameOverlayArrangeMessage, type GameOverlayPatch, type GameOverlayStatus } from '@/lib/contract/gameOverlay';
import { overlayApi } from '@/lib/contract/overlay';
import { ArrangeTrack, type ArrangeSaveRequest } from '@/lib/designer/arrangeSave';
import { copyName, sameJson } from '@/lib/designer/editor';
import { dropOverlayDesign, putOverlayDesign } from '@/lib/designer/layouts';
import { arrangeKit } from '@/lib/designer/overlayArrange';
import { MAX_OVERLAYS, freeOverlaySlot, isOverlaySlot, newOnScreen, type OverlayDesign, type OverlaySlot } from '@/lib/designer/overlayDesigns';
import { designer } from '@/lib/designer/store.svelte';
import { arrangeEnded } from '@/lib/gameOverlayCard';
import { app } from '@/lib/stores/app.svelte';
import { cockpitGuide } from '@/lib/stores/cockpitGuide.svelte';
import { partNeeds } from '@/lib/stores/partNeeds.svelte';
import { toast } from '@/lib/stores/toast.svelte';

class GameOverlayState {
  status = $state.raw<GameOverlayStatus | null>(null);
  /** The last refused change in words; cleared by the next one. */
  error = $state<string | null>(null);
  readonly on = $derived(this.status?.prefs.enabled ?? false);

  #asked = false;
  /** Goes up with every status taken: an answer that was overtaken is dropped. */
  #seq = 0;
  #track = new ArrangeTrack();
  /** Made by New overlay on screen and not saved since: deleted again when it ends with nothing kept. */
  #fresh: { slot: OverlaySlot; blank: OverlayDesign } | null = null;
  /** A save asked to open the editor after it. */
  #openAfter: string | null = null;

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

  /** Build on screen: only from the player's own button or key. Goes on with what was not saved, if any. */
  async arrange(slot: string): Promise<boolean> {
    this.error = null;
    try {
      designer.ensure();
      if (!designer.loaded) await designer.load();
      const d = isOverlaySlot(slot) ? designer.data.overlayDesigns[slot] : undefined;
      if (!d) throw new Error('There is no overlay in that place.');
      // When it cannot be asked, the bar warns rather than stays silent.
      // A new, empty one is a source nowhere yet.
      const inObs = this.#fresh?.slot === slot ? null : await overlayApi.status().then((o) => (!o.available ? null : o.enabled ? 'on' : 'off'), () => 'on' as const);
      const resume = this.status?.arrange_draft === slot;
      // What the parts need, as it is now: the overlay's window follows the changes itself.
      await partNeeds.ensure();
      await cockpitGuide.read();
      const kit = arrangeKit(d, { own: designer.data.panels, panels: designer.panels, looks: designer.looks, packs: designer.packItems }, inObs, partNeeds.facts, cockpitGuide.guide);
      const s = await gameOverlayApi.arrange(slot, kit, resume);
      if (s.arrange) this.#track.begin(s.arrange.session, slot, d, resume);
      this.#take(s);
      return true;
    } catch (e) {
      this.error = toContractError(e).message;
      return false;
    }
  }
  /**
   * New overlay on screen: an empty overlay of the monitor's shape (`size`, its pixels; none: 1920 x
   * 1080) in the next free place, then Build on screen on it. The page opens its drawer by itself.
   */
  async buildNew(size: { w: number; h: number } | null): Promise<boolean> {
    this.error = null;
    let slot: OverlaySlot | null = null;
    let blank: OverlayDesign | null = null;
    try {
      designer.ensure();
      if (!designer.loaded) await designer.load();
      await designer.change((l) => {
        slot = freeOverlaySlot(l.overlayDesigns ?? {}, designer.data.unread.overlayDesigns);
        if (!slot) throw new Error(`You have ${MAX_OVERLAYS} overlays: delete one to add another.`);
        const names = designer.overlays.map((x) => x.name);
        blank = newOnScreen(slot, names.includes('My overlay') ? copyName('My overlay', names, 'new') : 'My overlay', size);
        return putOverlayDesign(l, slot, blank);
      });
    } catch (e) {
      this.error = e instanceof Error && !('code' in e) ? e.message : toContractError(e).message;
      return false;
    }
    if (!slot || !blank) return false;
    this.#fresh = { slot, blank: designer.data.overlayDesigns[slot as OverlaySlot] ?? blank };
    if (await this.arrange(slot)) return true;
    await this.#dropFresh(slot);
    return false;
  }
  /** The empty overlay New overlay on screen made, deleted when it is still as it was made. */
  async #dropFresh(slot: string): Promise<void> {
    const f = this.#fresh;
    if (!f || f.slot !== slot) return;
    this.#fresh = null;
    if (!sameJson(designer.data.overlayDesigns[f.slot], f.blank)) return;
    await designer.change((l) => dropOverlayDesign(l, f.slot)).catch((e: unknown) => console.error('the empty overlay was not deleted:', e));
  }
  /** Open in editor, from the overlay's window: the overlay editor on that place. */
  #openEditor(slot: string): void {
    designer.editNext = slot;
    app.go('tele-designer');
  }

  /**
   * The player's global key (stores/hotkeys.svelte.ts): Build on screen on the chosen overlay. The
   * host ends a running one by itself before it asks here.
   */
  async buildChosen(): Promise<void> {
    if (!this.status) await this.read();
    const slot = this.status?.prefs.design;
    if (slot && (await this.arrange(slot))) return;
    toast('error', 'Not built on screen', slot ? this.error : 'Choose an overlay on the Game overlay page first.', { label: 'Game overlay', run: () => app.go('game-overlay') });
  }
  /** The other key: the editor on the chosen overlay, or the page to choose one. */
  async editChosen(): Promise<void> {
    if (!this.status) await this.read();
    const slot = this.status?.prefs.design;
    if (slot) this.#openEditor(slot);
    else app.go('game-overlay');
  }

  stopArranging(): Promise<boolean> {
    return this.#run(gameOverlayApi.arrangeStop());
  }

  #hear(m: GameOverlayArrangeMessage): void {
    if (m.kind === 'save') void this.#save(m.data);
    else if (m.kind === 'ended') void this.#ended(m.data);
  }
  async #ended({ slot, why, draft }: Extract<GameOverlayArrangeMessage, { kind: 'ended' }>['data']): Promise<void> {
    const open = why === 'editor' ? slot : why === 'saved' ? this.#openAfter : null;
    this.#openAfter = null;
    const went = await this.#track.ended(slot, draft);
    // Saved (as a copy too), or ended with nothing kept: an empty one made for it goes again.
    if (why === 'saved' || !went || !draft) await this.#dropFresh(slot);
    if (open && designer.data.overlayDesigns[open as OverlaySlot]) this.#openEditor(open);
    if (!went) return;
    const text = arrangeEnded(why, draft);
    const name = designer.overlays.find((d) => d.id === slot)?.name ?? 'The overlay';
    if (text) toast(draft || why === 'esc' ? 'info' : 'warning', `${name}: building on screen ended`, text, draft ? { label: 'Continue', run: () => void this.#again(slot) } : undefined, draft ? null : undefined);
  }
  async #again(slot: string): Promise<void> {
    if (!(await this.arrange(slot))) toast('error', 'Not built on screen', this.error);
  }
  async #save(m: ArrangeSaveRequest): Promise<void> {
    let outcome: ArrangeOutcome = { ok: false, why: 'error', message: 'Not saved.' };
    try {
      const r = await this.#track.save(designer, m);
      outcome = r.outcome;
      if (outcome.ok && m.open) this.#openAfter = outcome.slot;
      if (outcome.ok) toast('success', `Saved ${r.name}`, r.copied.length ? `Copied into yours: ${r.copied.join(', ')}.` : 'It shows over the game as you placed it.');
    } finally {
      await gameOverlayApi.arrangeSaved(m.session, outcome).catch((e: unknown) => console.error('the arrangement was not answered:', e));
    }
  }
}

export const gameOverlay = new GameOverlayState();
