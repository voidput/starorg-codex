/**
 * An assistant's draft on one of the player's displays, as the main window sees it
 * (docs/plans/specs/mcp-cockpit-designs.md, "Show on a display"). Rust holds it, in memory only
 * (draft_display.rs): the display's own cockpit, theme and page are never written, so there is
 * nothing to put back. Only a click of the player starts it, and only a display can have it: never a
 * stream overlay, the game overlay, OBS or a paired device.
 */
import { api, toContractError } from '@/lib/contract/client';
import { designDraftsApi, type DesignDraftOnDisplay } from '@/lib/contract/designDrafts';
import { DISPLAY_SLOTS, displayName, type DisplaySlot } from '@/lib/display';
import { oneAtATime } from '@/lib/oneAtATime';
import { displayWin } from './displayWin.svelte';
import { toast } from './toast.svelte';

class DraftDisplay {
  /** What is shown and where; null: no draft is on a display. */
  on = $state.raw<DesignDraftOnDisplay | null>(null);
  busy = $state(false);

  /** With the drafts' store, from the main window's start to its end. */
  start(): () => void {
    let live = true;
    let stop: (() => void) | null = null;
    void api
      .onDesignDraftDisplay(() => void this.load())
      .then((f) => (live ? (stop = f) : f()))
      .catch(() => {});
    void this.load();
    return () => {
      live = false;
      stop?.();
    };
  }

  readonly load = oneAtATime(async () => {
    try {
      this.on = await designDraftsApi.onDisplay();
    } catch {
      // Not known this time: the next event asks again.
    }
  });

  /** The display draft `id` is on; null: none. */
  slotOf(id: string): DisplaySlot | null {
    const s = this.on?.id === id ? this.on.slot : null;
    return DISPLAY_SLOTS.find((x) => x === s) ?? null;
  }

  /** The player's "Show on...". A display that was closed opens for it, and closes again at the stop. */
  async show(id: string, slot: DisplaySlot, live: boolean): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      const r = await designDraftsApi.show(id, slot, live);
      if (!r) toast('info', 'Not shown', 'This draft is not there any more.');
      else if (r.opened && !displayWin.isOpen(slot)) {
        try {
          // The window alone: nothing is chosen or remembered for this display.
          await displayWin.openSlot(slot, false);
        } catch (e) {
          await designDraftsApi.hide().catch(() => false);
          throw e;
        }
      }
    } catch (e) {
      toast('error', `Not shown on ${displayName(slot)}`, toContractError(e).message);
    } finally {
      this.busy = false;
    }
    await this.load();
  }

  async stop(): Promise<void> {
    try {
      await designDraftsApi.hide();
    } catch (e) {
      toast('error', 'Not stopped', toContractError(e).message);
    }
    await this.load();
  }

  /** Another cockpit goes on this display now: the draft goes first, and the display stays open. */
  makeRoom(slot: DisplaySlot): void {
    if (this.on?.slot !== slot) return;
    this.on = null;
    void designDraftsApi.hide(true).catch(() => false);
  }
}

export const draftDisplay = new DraftDisplay();
