/**
 * Saving what was arranged on screen (docs/plans/specs/game-overlay.md, Arrange on screen). The
 * overlay's window never saves: it hands the design to the host, and the main window saves it here,
 * through the designer's store, as the overlay editor does. Pure but for the given store; node tests
 * (tests/gameoverlayarrange.test.ts).
 */
import type { ArrangeOutcome, GameOverlayArrangeMessage } from '../contract/gameOverlay.ts';
import { copyName, sameJson } from './editor.ts';
import { putOverlayDesign, type LayoutsParts, type LoadedLayouts } from './layouts.ts';
import { MAX_OVERLAYS, freeOverlaySlot, isOverlaySlot, overlayList, parseOverlay, type OverlayDesign, type OverlaySlot } from './overlayDesigns.ts';
import { withOwnItems, type Borrowed } from './overlayUse.ts';
import { DesignerConflict } from './saveFlow.ts';

export type ArrangeSaveRequest = Extract<GameOverlayArrangeMessage, { kind: 'save' }>['data'];

/** What this window started: the design its kit was built from. */
export interface ArrangeStarted {
  session: number;
  slot: string;
  base: OverlayDesign;
}

/** The part of the designer's store it needs. */
export interface ArrangeStore {
  readonly data: LoadedLayouts;
  readonly panels: Borrowed['panels'];
  readonly looks: Borrowed['looks'];
  change(edit: (l: LayoutsParts) => LayoutsParts, unchanged: (l: LoadedLayouts) => boolean, force: boolean): Promise<void>;
}

export interface ArrangeSaved {
  outcome: ArrangeOutcome;
  /** The saved overlay's name, and the panels and looks of packs that were copied into the player's own. */
  name: string | null;
  copied: string[];
}

class NoRoom extends Error {}

const no = (why: 'conflict' | 'full' | 'error', message: string): ArrangeSaved => ({ outcome: { ok: false, why, message }, name: null, copied: [] });

export async function saveArrangement(store: ArrangeStore, m: ArrangeSaveRequest, started: ArrangeStarted | null): Promise<ArrangeSaved> {
  if (!started || started.session !== m.session || started.slot !== m.slot || !isOverlaySlot(m.slot)) return no('error', 'The app does not know this arrangement any more. Press Esc, then arrange again: what you moved is kept.');
  const read = parseOverlay(m.design, m.slot);
  if (!read || read.issues.length) return no('error', 'The arrangement could not be read, so nothing was saved.');
  const from: OverlaySlot = m.slot;
  const same = (l: LoadedLayouts) => sameJson(l.overlayDesigns[from], started.base);
  // Changed in this window's own editor: the store holds it already, so no save would be stale.
  if (!m.copy && !m.force && !same(store.data)) return no('conflict', 'This overlay was changed in the app meanwhile.');
  let to: OverlaySlot = from;
  let name = read.design.name;
  let copied: string[] = [];
  try {
    await store.change(
      (l) => {
        if (m.copy) {
          const free = freeOverlaySlot(l.overlayDesigns ?? {}, store.data.unread.overlayDesigns);
          if (!free) throw new NoRoom();
          to = free;
          name = copyName(read.design.name, overlayList(l.overlayDesigns ?? {}).map((d) => d.name));
        }
        const r = withOwnItems(store.data, l, { ...read.design, id: to, name }, { panels: store.panels, looks: store.looks });
        copied = r.copied;
        return putOverlayDesign(r.parts, to, r.design);
      },
      (fresh) => m.copy || same(fresh),
      m.force,
    );
  } catch (e) {
    if (e instanceof NoRoom) return no('full', `You have ${MAX_OVERLAYS} overlays: delete one in the app first.`);
    if (e instanceof DesignerConflict) return no('conflict', 'This overlay was changed in another window meanwhile.');
    const words = e && typeof e === 'object' && 'message' in e ? String(e.message) : String(e);
    return no('error', `Not saved: ${words}`);
  }
  return { outcome: { ok: true, slot: to }, name, copied };
}
