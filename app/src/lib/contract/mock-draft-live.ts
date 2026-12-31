/**
 * The steering half of an assistant's drafts in the in-browser mock (contract/design_draft_live.rs):
 * earlier rounds, the player's comments with the assistant's answers, and a draft on a display. It
 * keeps the rules the window has to live with (the round check, the caps, the states), not the
 * grammar of a place. `read`, `answer` and `wait` are the assistant's side, for renders and scripts.
 * One window: the display is the caller, so `design_draft_on_display` always carries the draft.
 */
import type * as D from './designDrafts';

const KEPT = 5;
const MAX_COMMENTS = 40;
const MAX_CHARS = 1000;

interface Drafts {
  find(id: string): D.DesignDraft | undefined;
  replace(d: D.DesignDraft): void;
}

const refuse = (message: string) => Object.assign(new Error(message), { code: 'invalid', message, detail: null });
const seconds = () => Math.floor(Date.now() / 1000);

export function createLiveDraftsMock(drafts: Drafts) {
  const rounds = new Map<string, D.DesignDraft[]>();
  const comments = new Map<string, D.DesignComment[]>();
  const waiting = new Set<string>();
  const onComments = new Set<(e: D.DesignDraftCommentsEvent) => void>();
  const onDisplay = new Set<(e: D.DesignDraftDisplayEvent) => void>();
  let shown: { slot: number; id: string; live: boolean; round: number } | null = null;
  let made = 0;

  const listOf = (id: string) => comments.get(id) ?? [];
  const told = (id: string) => setTimeout(() => onComments.forEach((f) => f({ id })), 0);
  const tellDisplay = (slot: number, showing: boolean) => setTimeout(() => onDisplay.forEach((f) => f({ slot, showing })), 0);
  const store = (id: string, list: D.DesignComment[]) => {
    comments.set(id, list);
    told(id);
  };
  const count = (id: string, s: D.DesignCommentState) => listOf(id).filter((c) => c.state === s).length;
  const keep = (d: D.DesignDraft) => rounds.set(d.id, [d, ...(rounds.get(d.id) ?? [])].slice(0, KEPT));
  const view = (d: D.DesignDraft): D.DesignDraft => ({
    ...d,
    rounds: (rounds.get(d.id) ?? []).map(({ round, updated, name }) => ({ round, updated, name })),
    comments: { open: count(d.id, 'open'), seen: count(d.id, 'seen'), answered: count(d.id, 'answered') },
    waiting: waiting.has(d.id),
  });
  const stop = (): boolean => {
    if (!shown) return false;
    tellDisplay(shown.slot, false);
    shown = null;
    return true;
  };
  /** After any change of the drafts: a new round is told, a draft that is over comes off its display. */
  const follow = () => {
    if (!shown) return;
    const d = drafts.find(shown.id);
    if (!d) stop();
    else if (d.round !== shown.round) {
      shown.round = d.round;
      tellDisplay(shown.slot, true);
    }
  };
  const now = (): D.DesignDraftOnDisplay | null => {
    const d = shown && drafts.find(shown.id);
    return shown && d ? { slot: shown.slot, id: shown.id, live: shown.live, opened: false, round: d.round, draft: structuredClone(d) } : null;
  };

  const handlers = {
    design_draft_round: ({ req }: { req: { id: string; round: number } }): D.DesignDraft | null => {
      const d = drafts.find(req.id) && rounds.get(req.id)?.find((r) => r.round === req.round);
      return d ? { ...structuredClone(d), answered: true } : null;
    },
    design_draft_go_back: ({ req }: { req: { id: string; round: number; to: number } }): D.DesignDraft | null => {
      const d = drafts.find(req.id);
      if (!d || d.round !== req.round) return null;
      const old = rounds.get(req.id)?.find((r) => r.round === req.to);
      if (!old) throw refuse('That version is not kept any more.');
      keep(d);
      const next = { ...old, created: d.created, updated: seconds(), round: d.round + 1, restored: req.to, answered: false };
      drafts.replace(next);
      return structuredClone(view(next));
    },
    design_draft_comments: ({ req }: { req: { id: string } }): D.DesignDraftComments => ({ state: 'ok', comments: structuredClone(listOf(req.id)), waiting: waiting.has(req.id) }),
    design_draft_comment_put: ({ req }: { req: D.DesignDraftCommentPut }): D.DesignComment | null => {
      const text = req.text.trim();
      if (!text) throw refuse('A comment needs some words.');
      if ([...text].length > MAX_CHARS) throw refuse(`A comment has at most ${MAX_CHARS} characters.`);
      if (!drafts.find(req.id)) return null;
      const list = listOf(req.id);
      const at = seconds();
      if (req.comment) {
        const old = list.find((c) => c.id === req.comment);
        if (!old) throw refuse('That comment is gone.');
        const { answer: _, ...rest } = old;
        const next: D.DesignComment = old.text === text ? old : { ...rest, text, changed: at, state: 'open' };
        store(req.id, list.map((c) => (c === old ? next : c)));
        return structuredClone(next);
      }
      if (list.length >= MAX_COMMENTS) throw refuse(`A draft has at most ${MAX_COMMENTS} comments: delete some first.`);
      const c: D.DesignComment = { id: `c-${(++made).toString(16).padStart(8, '0')}`, made: at, changed: at, round: req.round, on: structuredClone(req.on), text, state: 'open' };
      store(req.id, [...list, c]);
      return structuredClone(c);
    },
    design_draft_comment_reopen: ({ req }: { req: { id: string; comment: string } }): boolean => {
      const list = listOf(req.id);
      if (!drafts.find(req.id) || !list.some((c) => c.id === req.comment)) return false;
      store(req.id, list.map((c) => (c.id === req.comment ? { ...c, state: 'open', changed: seconds() } : c)));
      return true;
    },
    design_draft_comments_delete: ({ req }: { req: { id: string; comments: string[] } }): boolean => {
      const left = listOf(req.id).filter((c) => !req.comments.includes(c.id));
      if (left.length === listOf(req.id).length) return false;
      store(req.id, left);
      return true;
    },
    design_draft_show: ({ req }: { req: { id: string; slot: number; live: boolean } }): D.DesignDraftOnDisplay | null => {
      const d = drafts.find(req.id);
      if (!d) return null;
      if (shown && shown.slot !== req.slot) stop();
      shown = { ...req, round: d.round };
      tellDisplay(req.slot, true);
      return { ...now()!, draft: null };
    },
    design_draft_hide: (_: { keep_open?: boolean }): boolean => stop(),
    design_draft_on_display: ({ round }: { round?: number }): D.DesignDraftOnDisplay | null => {
      const n = now();
      return n && n.round === round ? { ...n, draft: null } : n;
    },
  };

  return {
    handlers,
    view,
    keep,
    follow,
    onComments: (cb: (e: D.DesignDraftCommentsEvent) => void) => {
      onComments.add(cb);
      return () => void onComments.delete(cb);
    },
    onDisplay: (cb: (e: D.DesignDraftDisplayEvent) => void) => {
      onDisplay.add(cb);
      return () => void onDisplay.delete(cb);
    },
    /** The assistant reads the open comments. */
    read(id: string) {
      store(id, listOf(id).map((c) => (c.state === 'open' ? { ...c, state: 'seen' } : c)));
    },
    /** The assistant answers a comment it has read. */
    answer(id: string, comment: string, text: string, round?: number) {
      store(id, listOf(id).map((c) => (c.id === comment && c.state !== 'open' ? { ...c, state: 'answered', answer: { text, at: seconds(), ...(round ? { round } : {}) } } : c)));
    },
    /** The assistant begins or stops waiting. */
    wait(id: string, yes: boolean) {
      if (yes) waiting.add(id);
      else waiting.delete(id);
      told(id);
    },
  };
}
