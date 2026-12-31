/**
 * An assistant's draft on this display window (docs/plans/specs/mcp-cockpit-designs.md, "Show on a
 * display"). The display asks the app what goes on it: when it opens, on the event, when it comes
 * into view, and every two seconds while a draft is drawn, so a lost event leaves it neither dead nor
 * on the draft. Being told "nothing" is also what makes its keys work again in Rust.
 */
import { api } from '@/lib/contract/client';
import { designDraftsApi, type DesignDraft, type DesignDraftOnDisplay } from '@/lib/contract/designDrafts';
import { readDraft } from '@/lib/designer/drafts';
import { designer } from '@/lib/designer/store.svelte';
import { oneAtATime } from '@/lib/oneAtATime';

const ASK_MS = 2000;
/** Longest the display stays black for the first answer before it shows its own cockpit (`late`). */
const FIRST_MS = 1500;

class DraftHere {
  /** Undefined: not told yet. Null: this display shows its own cockpit. */
  on = $state.raw<DesignDraftOnDisplay | null | undefined>(undefined);
  /** No answer yet, and it takes long: its own cockpit shows, but it is not used and starts nothing. */
  late = $state(false);
  /** A draft is there, and it is being read. */
  reading = $state(false);
  /** The last round that could be read; what is drawn. */
  draft = $state.raw<DesignDraft | null>(null);
  /** The current round when it cannot be read. */
  bad = $state<number | null>(null);
  /** The newest round this window was given. */
  #has: { id: string; round: number } | null = null;

  start(): () => void {
    let alive = true;
    let off: (() => void) | null = null;
    void api
      .onDesignDraftDisplay(() => void this.ask())
      .then((f) => (alive ? (off = f) : f()))
      .catch(() => {});
    const seen = () => void (document.visibilityState === 'visible' && this.ask());
    document.addEventListener('visibilitychange', seen);
    const every = setInterval(() => void (this.on && this.ask()), ASK_MS);
    const first = setTimeout(() => (this.late = this.on === undefined), FIRST_MS);
    void this.ask();
    return () => {
      alive = false;
      off?.();
      document.removeEventListener('visibilitychange', seen);
      clearInterval(every);
      clearTimeout(first);
    };
  }

  readonly ask = oneAtATime(async () => {
    let r: DesignDraftOnDisplay | null;
    try {
      r = await designDraftsApi.onDisplay(this.#has?.round);
      // The round this window has may be another draft's of the same number.
      if (r && !r.draft && r.id !== this.#has?.id) r = await designDraftsApi.onDisplay();
    } catch {
      this.on ??= null;
      return;
    }
    if (!r) {
      this.on = null;
      this.draft = null;
      this.reading = false;
      this.bad = null;
      this.#has = null;
      return;
    }
    if (r.draft) {
      this.#has = { id: r.id, round: r.draft.round };
      if (this.draft?.id !== r.id) {
        this.draft = null;
        this.bad = null;
        this.reading = true;
      }
      // Said at once: what follows may take seconds, and this display is the draft's from now on.
      this.on = r;
      // A draft is read as an import, against the player's own items.
      await designer.ready();
      const ok = readDraft(r.draft, designer.data, { panels: designer.panels }).ok;
      if (ok) this.draft = r.draft;
      else if (this.draft?.id !== r.id) this.draft = null;
      this.bad = ok ? null : r.draft.round;
      this.reading = false;
    }
    this.on = r;
  });

  async stop(): Promise<void> {
    await designDraftsApi.hide().catch(() => false);
    await this.ask();
  }
}

export const draftHere = new DraftHere();
