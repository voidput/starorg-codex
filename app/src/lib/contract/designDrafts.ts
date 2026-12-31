/**
 * An assistant's cockpit drafts in contract form (app/src-tauri/src/contract/design_drafts.rs and
 * design_draft_live.rs: comments, earlier rounds, a draft on a display;
 * docs/plans/specs/mcp-cockpit-designs.md): what waits for the player and the pictures the
 * assistant asked for. Reading them also starts the folder's watch while the player's switch is
 * on. A `document` is untrusted: `buildPreview` reads it, as an import. Re-exported by types.ts.
 */
import { call } from './client';
import type { CockpitLayoutsSave, CockpitLayoutsView, CockpitObject } from './cockpit';

/** Event (no payload): drafts or pictures changed, or the switch went off; read them again. */
export const DESIGN_DRAFTS_EVENT = 'design-drafts';
/** Event ({@link DesignDraftCommentsEvent}): a draft's comments changed, or an assistant began or stopped waiting. */
export const DESIGN_DRAFT_COMMENTS_EVENT = 'design-draft-comments';
/** Event ({@link DesignDraftDisplayEvent}): a draft came on a display, went off, or has a new round there. */
export const DESIGN_DRAFT_DISPLAY_EVENT = 'design-draft-display';
/** Comments a draft may have, characters and line breaks of one, characters of a name in {@link DesignCommentOn}. */
export const MAX_COMMENTS = 40;
export const MAX_COMMENT_CHARS = 1000;
export const MAX_COMMENT_BREAKS = 20;
export const MAX_PLACE_NAME = 60;
/** Rounds kept before the current one. */
export const KEPT_ROUNDS = 5;
/** Longest side of a picture, in pixels. */
export const PICTURE_MAX_SIDE = 1280;
/** Longest PNG, as base64. */
export const PICTURE_MAX_CHARS = 4194304;

export type DesignDraftKind = 'design' | 'panel' | 'look' | 'overlay';
export type DesignDraftState = 'shown' | 'unreadable' | 'saved' | 'discarded';

export interface DesignDraft {
  id: string;
  kind: DesignDraftKind;
  /** From the document, cleaned; only to show. */
  name: string;
  /** Unix seconds. */
  created: number;
  updated: number;
  round: number;
  /** The player went back: the earlier round this one is a copy of. */
  restored: number | null;
  /** The kept rounds before this one, newest first (a round of an older server is missing). */
  rounds: DesignDraftRoundInfo[];
  /** How many comments it has, by state. */
  comments: { open: number; seen: number; answered: number };
  /** An assistant waits for the player's word on this draft now. */
  waiting: boolean;
  /** The player's item it is a change of, and the file revision the assistant read. */
  replaces: { id: string; rev: number } | null;
  /** With `replaces` of a design: the document's own refs (`u0`, `l0`) to the player's items. */
  own: Record<string, string>;
  /** This round already has an answer (shown or unreadable). */
  answered: boolean;
  document: CockpitObject;
}

export interface DesignDraftRoundInfo {
  round: number;
  /** Unix seconds. */
  updated: number;
  name: string;
}

export type DesignCommentWhat = 'all' | 'page' | 'panel' | 'part' | 'area';
/** `open`: not read yet. `seen`: a tool's answer carried it. */
export type DesignCommentState = 'open' | 'seen' | 'answered';
/** `damaged`: reads as none, the next comment replaces it. `newer`: a newer app wrote it; it is left alone. */
export type DesignCommentsFile = 'ok' | 'damaged' | 'newer';

/**
 * What a comment is about, as it was in the comment's round; never rewritten (look the place up again in
 * the round on the screen). Rust refuses anything else than: `all` alone; `page` with `page`; `panel` with
 * `panel`; `part` with `panel` and `part`; `area` with `area`. `shape` may go with each, and `page` with
 * the last three. By the draft's kind: a look has only `all`; a panel's own draft has no `page`; in a
 * design and an overlay everything but `all` names its `page`; only a design has a `shape`.
 */
export interface DesignCommentOn {
  what: DesignCommentWhat;
  /** The arrangement that was drawn, for a design. */
  shape?: string;
  /** `at`: 0 to 9. */
  page?: { at: number; name: string };
  /** `ref`: the document's own (`u0`) or a ready-made panel's id. `box`: as `area`, any size. */
  panel?: { ref: string; name: string; box: [number, number, number, number] };
  /** `at`: as in the document, whole numbers on the panel's 24 by 24 grid. `reads`: the one signal or action it is bound to. */
  part?: { kind: string; name: string; at: [number, number, number, number]; reads?: string };
  /** `[x, y, w, h]` in thousandths of the page: whole numbers inside 0 to 1000, `w` and `h` at least 10. */
  area?: [number, number, number, number];
}

export interface DesignComment {
  id: string;
  /** Unix seconds. */
  made: number;
  changed: number;
  /** The round the player looked at. */
  round: number;
  on: DesignCommentOn;
  /** The player's words, line breaks kept. */
  text: string;
  state: DesignCommentState;
  /** The assistant's words: untrusted, plain text, one line. Stays when the comment is reopened. */
  answer?: { text: string; at: number; round?: number };
}

export interface DesignDraftComments {
  state: DesignCommentsFile;
  /** Oldest first. */
  comments: DesignComment[];
  waiting: boolean;
}

export interface DesignDraftCommentPut {
  id: string;
  /** An earlier comment that gets these words: it is open again and loses its answer; its place stays. */
  comment?: string | null;
  /** The round the player looked at: 1 to the current one. */
  round: number;
  on: DesignCommentOn;
  text: string;
}

export interface DesignDraftCommentsEvent {
  /** The draft. */
  id: string;
}

/** The draft that is on a display. */
export interface DesignDraftOnDisplay {
  slot: number;
  id: string;
  live: boolean;
  /** The display was closed before: open it now (`telemetry_display_open`); it closes again at the stop. */
  opened: boolean;
  /** The current round; null: it cannot be read just now, keep the last good one. */
  round: number | null;
  /** Only for the display itself, and null when it named this round as the one it has. */
  draft: DesignDraft | null;
}

/** Every window hears it: a display leaves another slot's alone. */
export interface DesignDraftDisplayEvent {
  slot: number;
  showing: boolean;
}

export interface DesignPicture {
  id: string;
  /** A screen shape; null: the design's own. */
  shape: string | null;
  /** 1 is the first. */
  page: number;
  /** The tab open in each place with several panels, 1 the first; left out: that. */
  tab?: number;
  width: number;
  document: CockpitObject;
}

export interface DesignDraftsView {
  on: boolean;
  /** The folder holds so many foreign files that drafts may be missed. */
  too_many: boolean;
  drafts: DesignDraft[];
  pictures: DesignPicture[];
}

/** Something the import left out or changed, for the assistant: no path of this PC, no device, no live value. */
export interface DesignDraftPart {
  path: string;
  what: string;
  detail: string;
}

export interface DesignDraftAnswer {
  id: string;
  /** The round it is about. */
  round: number;
  state: DesignDraftState;
  error?: string | null;
  parts?: DesignDraftPart[];
}

/** The document with the draft in it, for the round the player saw. */
export interface DesignDraftSave {
  id: string;
  round: number;
  /** The id of the item in `save.doc` that the draft became. */
  saved_as: string;
  save: CockpitLayoutsSave;
}

export interface DesignPictureAnswer {
  id: string;
  /** A PNG as base64. */
  png?: string | null;
  error?: string | null;
}

export interface DesignDraftCommandMap {
  design_drafts_get: [Record<string, never>, DesignDraftsView];
  design_draft_answer: [{ req: DesignDraftAnswer }, boolean];
  design_draft_save: [{ req: DesignDraftSave }, CockpitLayoutsView | null];
  design_picture_answer: [{ req: DesignPictureAnswer }, boolean];
  design_draft_round: [{ req: { id: string; round: number } }, DesignDraft | null];
  design_draft_go_back: [{ req: { id: string; round: number; to: number } }, DesignDraft | null];
  design_draft_comments: [{ req: { id: string } }, DesignDraftComments];
  design_draft_comment_put: [{ req: DesignDraftCommentPut }, DesignComment | null];
  design_draft_comment_reopen: [{ req: { id: string; comment: string } }, boolean];
  design_draft_comments_delete: [{ req: { id: string; comments: string[] } }, boolean];
  design_draft_show: [{ req: { id: string; slot: number; live: boolean } }, DesignDraftOnDisplay | null];
  design_draft_hide: [{ keep_open?: boolean }, boolean];
  design_draft_on_display: [{ round?: number }, DesignDraftOnDisplay | null];
}

/** Same order as `DESIGN_DRAFT_COMMAND_NAMES` in contract/design_drafts.rs (a Rust test compares them). */
export const DESIGN_DRAFT_COMMANDS = [
  'design_drafts_get',
  'design_draft_answer',
  'design_draft_save',
  'design_picture_answer',
] as const satisfies readonly (keyof DesignDraftCommandMap)[];

/** Same order as `DESIGN_DRAFT_LIVE_COMMAND_NAMES` in contract/design_draft_live.rs (a Rust test compares them). */
export const DESIGN_DRAFT_LIVE_COMMANDS = [
  'design_draft_round',
  'design_draft_go_back',
  'design_draft_comments',
  'design_draft_comment_put',
  'design_draft_comment_reopen',
  'design_draft_comments_delete',
  'design_draft_show',
  'design_draft_hide',
  'design_draft_on_display',
] as const satisfies readonly (keyof DesignDraftCommandMap)[];

const none = {} as Record<string, never>;

export const designDraftsApi = {
  get: () => call('design_drafts_get', none),
  /** False: a newer round is there, or the draft is gone; nothing was written. */
  answer: (req: DesignDraftAnswer) => call('design_draft_answer', { req }),
  /** Saves as `cockpit_layouts_save` does and ends the draft, in one step. Null: that round no longer waits; nothing was saved. */
  save: (req: DesignDraftSave) => call('design_draft_save', { req }),
  /** False: nobody waits for it any more. */
  answerPicture: (req: DesignPictureAnswer) => call('design_picture_answer', { req }),
  /** One kept round. Null: it is not kept (any more). */
  round: (id: string, round: number) => call('design_draft_round', { req: { id, round } }),
  /** The content of round `to` as a new round after `round`, the newest the player knows. Null: that is not the current one any more; nothing changed. */
  goBack: (id: string, round: number, to: number) => call('design_draft_go_back', { req: { id, round, to } }),
  comments: (id: string) => call('design_draft_comments', { req: { id } }),
  /** Null: the draft is gone. Refusals (too long, 41 comments, file of a newer app) are thrown with words for the player. */
  putComment: (req: DesignDraftCommentPut) => call('design_draft_comment_put', { req }),
  /** False: the comment or its draft is gone. */
  reopenComment: (id: string, comment: string) => call('design_draft_comment_reopen', { req: { id, comment } }),
  deleteComments: (id: string, comments: string[]) => call('design_draft_comments_delete', { req: { id, comments } }),
  /** Puts it on a display; then open the display when `opened`, and `hide()` if it does not open. Null: the draft is gone. */
  show: (id: string, slot: number, live: boolean) => call('design_draft_show', { req: { id, slot, live } }),
  /** `keepOpen`: something else goes on that display now, so it stays open. False: no draft was on it. */
  hide: (keepOpen = false) => call('design_draft_hide', { keep_open: keepOpen }),
  /** For a display only its own, with the draft unless it has `round` already. Null: nothing (its keys work again). */
  onDisplay: (round?: number) => call('design_draft_on_display', round === undefined ? {} : { round }),
};
