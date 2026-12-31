/**
 * The cockpit drafts of the player's assistant in the main window (docs/plans/specs/
 * mcp-cockpit-designs.md): read once at the start and again on every `design-drafts` event (Rust
 * watches the folder, and only while the switch is on). Each new round is read as an import and
 * its answer (shown, or why not) handed back; the pictures the assistant asked for are drawn one
 * at a time (lib/designer/picture.ts, loaded when the first is asked for).
 *
 * The player's comments are read per draft, when the workspace asks (`readComments`) and on every
 * `design-draft-comments` event. Reads never pile up: one runs and at most one waits, however fast
 * an assistant hands in rounds. A read that fails keeps what was there.
 */
import { api } from '@/lib/contract/client';
import { designDraftsApi, type DesignDraft, type DesignDraftComments, type DesignDraftsView, type DesignPicture } from '@/lib/contract/designDrafts';
import { readDraft } from '@/lib/designer/drafts';
import { designer } from '@/lib/designer/store.svelte';
import { oneAtATime } from '@/lib/oneAtATime';
import { draftDisplay } from './draftDisplay.svelte';

const NONE: DesignDraftsView = { on: false, too_many: false, drafts: [], pictures: [] };

class DesignDrafts {
  view = $state.raw<DesignDraftsView>(NONE);
  readonly waiting = $derived(this.view.drafts.length);
  /** The comments read so far, by draft. */
  comments = $state.raw<Readonly<Record<string, DesignDraftComments>>>({});
  #comments = new Map<string, () => Promise<void>>();
  #drawing = new Set<string>();
  #queue: Promise<void> = Promise.resolve();

  /** From the main window's start to its end. */
  start(): () => void {
    let live = true;
    const stops: (() => void)[] = [draftDisplay.start()];
    const keep = (f: () => void) => void (live ? stops.push(f) : f());
    void api
      .onDesignDrafts(() => void this.load())
      .then(keep)
      .catch(() => {});
    void api
      .onDesignDraftComments((e) => void this.readComments(e.id))
      .then(keep)
      .catch(() => {});
    void this.load();
    return () => {
      live = false;
      for (const f of stops) f();
    };
  }

  /** Reads the drafts again; done when what was there at the call is in `view`. */
  readonly load = oneAtATime(() => this.#load());

  async #load(): Promise<void> {
    try {
      const v = await designDraftsApi.get();
      this.view = { on: v.on === true, too_many: v.too_many === true, drafts: Array.isArray(v.drafts) ? v.drafts : [], pictures: Array.isArray(v.pictures) ? v.pictures : [] };
    } catch {
      // No main window (or no such command): nothing waits. One failed read changes nothing.
      return;
    }
    const gone = Object.keys(this.comments).filter((id) => !this.view.drafts.some((d) => d.id === id));
    if (gone.length) {
      this.comments = Object.fromEntries(Object.entries(this.comments).filter(([id]) => !gone.includes(id)));
      for (const id of gone) this.#comments.delete(id);
    }
    if (!this.view.drafts.length && !this.view.pictures.length) return;
    await designer.ready();
    for (const d of this.view.drafts) if (!d.answered) await this.#answer(d);
    for (const p of this.view.pictures) this.#draw(p);
  }

  /** One draft's comments and whether an assistant waits on it. */
  readComments(id: string): Promise<void> {
    let read = this.#comments.get(id);
    if (!read) {
      read = oneAtATime(async () => {
        const c = await designDraftsApi.comments(id).catch(() => null);
        if (c && this.view.drafts.some((d) => d.id === id)) this.comments = { ...this.comments, [id]: { ...c, comments: Array.isArray(c.comments) ? c.comments : [] } };
      });
      this.#comments.set(id, read);
    }
    return read();
  }

  /** How many comments it has, by state: as last read, else as the draft came with. */
  countOf(d: DesignDraft): DesignDraft['comments'] {
    const c = this.comments[d.id]?.comments;
    if (!c) return d.comments ?? { open: 0, seen: 0, answered: 0 };
    const n = { open: 0, seen: 0, answered: 0 };
    for (const x of c) n[x.state]++;
    return n;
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
