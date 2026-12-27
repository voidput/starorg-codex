/**
 * An assistant's cockpit drafts in contract form (app/src-tauri/src/contract/design_drafts.rs;
 * docs/plans/specs/mcp-cockpit-designs.md): what waits for the player and the pictures the
 * assistant asked for. Reading them also starts the folder's watch while the player's switch is
 * on. A `document` is untrusted: `buildPreview` reads it, as an import. Re-exported by types.ts.
 */
import { call } from './client';
import type { CockpitLayoutsSave, CockpitLayoutsView, CockpitObject } from './cockpit';

/** Event (no payload): drafts or pictures changed, or the switch went off; read them again. */
export const DESIGN_DRAFTS_EVENT = 'design-drafts';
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
  /** The player's item it is a change of, and the file revision the assistant read. */
  replaces: { id: string; rev: number } | null;
  /** With `replaces` of a design: the document's own refs (`u0`, `l0`) to the player's items. */
  own: Record<string, string>;
  /** This round already has an answer (shown or unreadable). */
  answered: boolean;
  document: CockpitObject;
}

export interface DesignPicture {
  id: string;
  /** A screen shape; null: the design's own. */
  shape: string | null;
  /** 1 is the first. */
  page: number;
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
}

/** Same order as `DESIGN_DRAFT_COMMAND_NAMES` in contract/design_drafts.rs (a Rust test compares them). */
export const DESIGN_DRAFT_COMMANDS = [
  'design_drafts_get',
  'design_draft_answer',
  'design_draft_save',
  'design_picture_answer',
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
};
