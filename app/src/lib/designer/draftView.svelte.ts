/**
 * One round of an assistant's draft as the window shows it: read as an import, the items as they
 * would be saved, and what the player has to know before a click. Shared by the card
 * (AssistantDraft.svelte), the workspace (DraftWorkspace.svelte) and the draft on a display
 * (DraftOnDisplay.svelte), so all of them draw and say the same. Nothing is saved here
 * (draftActions.ts).
 *
 * New items are drawn under ids that stay the same from round to round (`seeded`): a drawing is
 * changed in place. A save makes its own.
 */
import type { DesignDraft } from '@/lib/contract/designDrafts';
import { sceneOf } from './anchors';
import { applyDraft, draftChanges, droppedBefore, keepsBefore, readDraft, roomForOverlay } from './drafts';
import { seeded } from './rounds';
import { designer } from './store.svelte';
import { panelFor } from './viewer';

export interface DraftViewOpts {
  shown: () => DesignDraft;
  /** The tick to keep the dangerous buttons. */
  keep?: () => boolean;
  /** The game's action names, to mark the ones it does not know. */
  game?: () => ReadonlySet<string> | null;
  /** No room for another design. */
  full?: () => boolean;
}

export type DraftView = ReturnType<typeof createDraftView>;

export function createDraftView(o: DraftViewOpts) {
  const shown = $derived(o.shown());
  const reading = $derived(readDraft(shown, designer.data, { keepDangerous: o.keep?.() ?? false, gameActions: o.game?.() ?? null, panels: designer.panels }));
  const over = $derived(reading.ok ? reading.over : null);
  const preview = $derived(reading.ok ? reading.preview : null);
  /** As it would be saved; what is drawn and compared. */
  const next = $derived(reading.ok ? applyDraft(reading, designer.data, !!reading.over, seeded(shown.id)) : null);
  const changes = $derived(next && over ? draftChanges(next, designer.data, designer.panels) : []);
  const removed = $derived(preview ? preview.panels.reduce((n, p) => n + p.removed.length, 0) : 0);
  const pages = $derived(next?.design?.pages ?? next?.overlay?.pages ?? []);
  const nowDesign = $derived(over && shown.kind === 'design' ? (designer.designs.find((d) => d.id === over.id) ?? null) : null);
  const nowOverlay = $derived(over && shown.kind === 'overlay' ? (designer.overlays.find((d) => d.id === over.id) ?? null) : null);
  const panels = $derived({ ...designer.panels, ...Object.fromEntries((next?.panels ?? []).map((x) => [x.id, { panel: x.panel }])) });
  const looks = $derived({ ...designer.looks, ...Object.fromEntries((next?.looks ?? []).map((x) => [x.id, x.look])) });
  const name = $derived(preview?.name ?? shown.name);
  /** Nothing of the file is known, so nothing can be said about what it holds, and it is never written over. */
  const fileNewer = $derived(designer.data.state === 'newer');
  const cannotAdd = $derived((((shown.kind === 'design' && o.full?.()) || (shown.kind === 'overlay' && !roomForOverlay(designer.data))) ?? false) && !fileNewer);
  const dangerous = $derived(preview ? removed + preview.panels.reduce((n, p) => n + p.buttons.filter((b) => b.dangerous).length, 0) : 0);
  /** The kept version: a Replace of what the assistant wrote leaves it, any other takes its place. */
  const stays = $derived(!!over && keepsBefore(designer.data, over, shown.kind));
  const drops = $derived(over && !over.newer ? droppedBefore(designer.data, over, shown.kind) : null);
  /** What it holds, with the document's own refs: where comments and marks go. */
  const scene = $derived(preview ? sceneOf(shown.kind, preview, (ref) => panelFor(ref, designer.panels)) : null);
  return {
    get shown() { return shown; },
    get reading() { return reading; },
    get over() { return over; },
    get preview() { return preview; },
    get next() { return next; },
    get changes() { return changes; },
    get removed() { return removed; },
    get pages() { return pages; },
    get nowDesign() { return nowDesign; },
    get nowOverlay() { return nowOverlay; },
    /** The page there is now that goes with page `i` of the draft: by name, else by place; -1: a new page. */
    nowPage(i: number): number {
      const now = nowDesign ?? nowOverlay;
      const at = now ? now.pages.findIndex((p) => p.name === pages[i]?.name) : -1;
      return at >= 0 ? at : now && i < now.pages.length ? i : -1;
    },
    get panels() { return panels; },
    get looks() { return looks; },
    get name() { return name; },
    get fileNewer() { return fileNewer; },
    get cannotAdd() { return cannotAdd; },
    get dangerous() { return dangerous; },
    get stays() { return stays; },
    get drops() { return drops; },
    get scene() { return scene; },
  };
}
