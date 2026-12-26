/**
 * The cockpit drafts of the player's assistant in the main window (docs/plans/specs/
 * mcp-cockpit-designs.md): read once at the start and again on every `design-drafts` event (Rust
 * watches the folder, and only while the switch is on). Each new round is read as an import and
 * its answer (shown, or why not) handed back; the pictures the assistant asked for are drawn one
 * at a time (lib/designer/picture.ts, loaded when the first is asked for).
 */
import { api } from '@/lib/contract/client';
import { designDraftsApi, type DesignDraft, type DesignDraftsView, type DesignPicture } from '@/lib/contract/designDrafts';
import { readDraft } from '@/lib/designer/drafts';
import { designer } from '@/lib/designer/store.svelte';

const NONE: DesignDraftsView = { on: false, too_many: false, drafts: [], pictures: [] };

class DesignDrafts {
  view = $state.raw<DesignDraftsView>(NONE);
  readonly waiting = $derived(this.view.drafts.length);
  #loads = 0;
  #drawing = new Set<string>();
  #queue: Promise<void> = Promise.resolve();

  /** From the main window's start to its end. */
  start(): () => void {
    let live = true;
    let stop: (() => void) | null = null;
    void api
      .onDesignDrafts(() => void this.load())
      .then((f) => (live ? (stop = f) : f()))
      .catch(() => {});
    void this.load();
    return () => {
      live = false;
      stop?.();
    };
  }

  async load(): Promise<void> {
    const n = ++this.#loads;
    try {
      const v = await designDraftsApi.get();
      if (n !== this.#loads) return;
      this.view = { on: v.on === true, too_many: v.too_many === true, drafts: Array.isArray(v.drafts) ? v.drafts : [], pictures: Array.isArray(v.pictures) ? v.pictures : [] };
    } catch {
      // No main window (or no such command): nothing waits.
      if (n === this.#loads) this.view = NONE;
      return;
    }
    if (!this.view.drafts.length && !this.view.pictures.length) return;
    await this.#designs();
    for (const d of this.view.drafts) if (!d.answered) await this.#answer(d);
    for (const p of this.view.pictures) this.#draw(p);
  }

  /** The player's own items, which a draft may be a change of and a picture may use. */
  async #designs(): Promise<void> {
    if (designer.loaded) return;
    designer.ensure();
    for (let i = 0; i < 100 && !designer.loaded; i++) await new Promise((r) => setTimeout(r, 50));
  }

  async #answer(d: DesignDraft): Promise<void> {
    const r = readDraft(d, designer.data, { panels: designer.panels });
    // Not told this time: the next event or start tries again.
    await designDraftsApi.answer({ id: d.id, round: d.round, state: r.ok ? 'shown' : 'unreadable', error: r.ok ? null : r.error, parts: r.parts }).catch(() => false);
  }

  #draw(p: DesignPicture): void {
    if (this.#drawing.has(p.id)) return;
    this.#drawing.add(p.id);
    this.#queue = this.#queue.then(async () => {
      let png: string | null = null;
      let error: string | null = null;
      try {
        const { drawPicture } = await import('@/lib/designer/picture');
        png = await drawPicture(p);
      } catch (e) {
        // PictureError has words for the assistant; anything else stays here.
        error = e instanceof Error && e.name === 'PictureError' ? e.message : 'the app could not draw it';
      }
      await designDraftsApi.answerPicture({ id: p.id, png, error }).catch(() => false);
      this.#drawing.delete(p.id);
    });
  }
}

export const drafts = new DesignDrafts();
