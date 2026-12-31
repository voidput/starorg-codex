<script lang="ts">
  /**
   * One draft of the player's assistant (docs/plans/specs/mcp-cockpit-designs.md): drawn with
   * sample values, for a change beside the version there is now, with what changed in short lines
   * and, as Import shows it, every button with the action it really presses. Nothing is saved
   * before Save as new or Replace. It shows the round it was opened with: a newer one is told and
   * comes in on a click, never by itself; saving names the round shown, and Rust refuses any other.
   * "Open live view" is the workspace (DraftWorkspace.svelte), which follows the rounds and takes
   * the player's comments.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import MessageSquare from '@lucide/svelte/icons/message-square';
  import Radio from '@lucide/svelte/icons/radio';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { untrack } from 'svelte';
  import { Button } from '@/components/ui/button';
  import DraftActions from './DraftActions.svelte';
  import DraftDrawing from './DraftDrawing.svelte';
  import DraftFacts from './DraftFacts.svelte';
  import type { DesignDraft } from '@/lib/contract/designDrafts';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { SHAPE_LABEL } from '@/lib/designer/designs';
  import { createDraftView } from '@/lib/designer/draftView.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { cn } from '@/lib/utils';

  let { draft, sample, game, full, startOpen, onedit, ondone, onlive }: { draft: DesignDraft; sample: TelemetrySignals; /** Actions the game lists now; null: not known. */ game: ReadonlySet<string> | null; /** No room for another design. */ full: boolean; startOpen: boolean; onedit: (id: string, kind: DesignDraft['kind']) => void; /** The draft is saved, replaced or discarded: its card goes. */ ondone: () => void; /** Opens the workspace. */ onlive: () => void } = $props();

  const uid = $props.id();
  let open = $state(untrack(() => startOpen));
  let shown = $state.raw(untrack(() => draft));
  let keep = $state(false);
  let page = $state(0);
  let asking = $state(false);

  const KIND = { design: 'design', panel: 'panel', look: 'look', overlay: 'stream overlay' } as const;
  const newer = $derived(draft.round !== shown.round);
  const view = createDraftView({ shown: () => shown, keep: () => keep, game: () => game, full: () => full });
  const over = $derived(view.over);
  const next = $derived(view.next);
  const nowPage = $derived(view.nowPage(page));
  const said = $derived(drafts.countOf(draft));
  const comments = $derived(said.open + said.seen + said.answered);

  function showNewer() {
    shown = draft;
    keep = false;
    page = 0;
    asking = false;
  }
</script>

<li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3 p-3">
  <h3>
    <button type="button" class="focus-visible:ring-ring/60 flex w-full min-w-0 items-center gap-2 rounded-md text-left outline-none focus-visible:ring-2 pointer-coarse:min-h-11" data-draft-head aria-expanded={open} aria-controls="{uid}-body" onclick={() => (open = !open)}>
      <ChevronRight class={cn('size-4 shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
      <span class="min-w-0 text-[14px] font-semibold [overflow-wrap:anywhere]">{over ? `Change of ${over.name}` : shown.replaces && view.fileNewer ? `Change of ${view.name}` : `New ${KIND[shown.kind]}: ${view.name}`}</span>
      {#if shown.round > 1}<span class="text-muted-foreground shrink-0 text-[12px]">version {shown.round}</span>{/if}
    </button>
  </h3>
  <div id="{uid}-body" class="grid min-w-0 gap-3" hidden={!open}>
    {#if open}
      {#if view.reading.ok}
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
          <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" data-draft-live={draft.id} onclick={onlive}><Radio aria-hidden="true" /> Open live view</Button>
          <span class="text-muted-foreground min-w-0 text-[12.5px]">Follows your assistant's changes and takes your comments.</span>
          {#if comments}<span class="flex items-center gap-1 text-[12.5px]"><MessageSquare class="size-3.5 shrink-0" aria-hidden="true" /> {comments === 1 ? '1 comment' : `${comments} comments`}</span>{/if}
        </div>
      {/if}
      <div role="status" class="empty:hidden">
        {#if newer}
          <div class="border-primary/50 bg-primary/5 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border px-3 py-2 text-[13px]">
            <span class="min-w-40 flex-1">A newer version of this draft arrived. You still see the one before.</span>
            <Button size="sm" variant="outline" onclick={showNewer}>Show the newer version</Button>
          </div>
        {/if}
      </div>
      {#if !view.reading.ok}
        <p class="text-destructive flex items-start gap-1.5 text-[13px]"><CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> This draft cannot be read: {view.reading.error} Your assistant is told, and can hand it in again.</p>
      {:else if next}
        {#if view.fileNewer}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Your designs file was made by a newer version of the app: this draft can be saved once the app is updated.</p>
        {:else if shown.replaces && !over}<p class="text-muted-foreground text-[12.5px]">It was a change of one of yours that is no longer there: it can be saved as new.</p>{/if}
        {#if view.pages.length > 1}
          <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Page shown">
            {#each view.pages as p, i (p.id)}<Button size="xs" variant={i === page ? 'secondary' : 'ghost'} class="pointer-coarse:min-h-11" aria-pressed={i === page} onclick={() => (page = i)}>{p.name}</Button>{/each}
          </div>
        {/if}
        <div class={cn('grid min-w-0 gap-3', over && 'grid-cols-[repeat(auto-fit,minmax(min(100%,300px),1fr))]')}>
          {#if over}
            <figure class="grid min-w-0 content-start gap-1">
              <figcaption class="text-muted-foreground text-[12px]">Now</figcaption>
              {#if shown.kind === 'design' || shown.kind === 'overlay'}
                {#if nowPage >= 0}<DraftDrawing design={view.nowDesign} overlay={view.nowOverlay} page={nowPage} panels={designer.panels} looks={designer.looks} {sample} />
                {:else}<p class="text-muted-foreground rounded-md border border-dashed p-4 text-center text-[12.5px]">This page is new.</p>{/if}
              {:else}<DraftDrawing panel={shown.kind === 'panel' ? (designer.data.panels[over.id]?.panel ?? null) : null} look={shown.kind === 'look' ? (designer.data.looks[over.id] ?? null) : null} panels={designer.panels} looks={designer.looks} {sample} />{/if}
            </figure>
          {/if}
          <figure class="grid min-w-0 content-start gap-1">
            <figcaption class="text-muted-foreground text-[12px]">{over ? 'The draft' : 'With sample values'}{next.design ? ` · ${SHAPE_LABEL[next.design.hints.shape]}` : next.overlay ? ` · ${next.overlay.w} x ${next.overlay.h}` : ''}</figcaption>
            <DraftDrawing design={next.design} overlay={next.overlay} {page} panel={shown.kind === 'panel' ? (next.panels[0]?.panel ?? null) : null} look={shown.kind === 'look' ? (next.looks[0]?.look ?? null) : null} panels={view.panels} looks={view.looks} {sample} />
          </figure>
        </div>
        <DraftFacts {view} bind:keep />
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <DraftActions {view} {newer} bind:asking {onedit} {ondone} />
      </div>
    {/if}
  </div>
</li>
