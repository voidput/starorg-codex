<script lang="ts">
  /**
   * One draft of the player's assistant (docs/plans/specs/mcp-cockpit-designs.md): drawn with
   * sample values, for a change beside the version there is now, with what changed in short lines
   * and, as Import shows it, every button with the action it really presses. Nothing is saved
   * before Save as new or Replace. It shows the round it was opened with: a newer one is told and
   * comes in on a click, never by itself; saving names the round shown, and Rust refuses any other.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { untrack } from 'svelte';
  import ActionDialog from '@/components/common/ActionDialog.svelte';
  import ConfirmButton from '@/components/common/ConfirmButton.svelte';
  import { Button } from '@/components/ui/button';
  import DraftDrawing from './DraftDrawing.svelte';
  import ImportItems from './ImportItems.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { designDraftsApi, type DesignDraft } from '@/lib/contract/designDrafts';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { SHAPE_LABEL } from '@/lib/designer/designs';
  import { addEdit, applyDraft, draftChanges, droppedBefore, fingerprint, keepsBefore, readDraft, replaceEdit, roomForOverlay, savedId } from '@/lib/designer/drafts';
  import { fmtDateTime } from '@/lib/format';
  import { DesignerConflict, designer } from '@/lib/designer/store.svelte';
  import { cn } from '@/lib/utils';
  import { drafts } from '@/lib/stores/designDrafts.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { draft, sample, game, full, startOpen, onedit, ondone }: { draft: DesignDraft; sample: TelemetrySignals; /** Actions the game lists now; null: not known. */ game: ReadonlySet<string> | null; /** No room for another design. */ full: boolean; startOpen: boolean; onedit: (id: string, kind: DesignDraft['kind']) => void; /** The draft is saved, replaced or discarded: its card goes. */ ondone: () => void } = $props();

  const uid = $props.id();
  let open = $state(untrack(() => startOpen));
  let shown = $state.raw(untrack(() => draft));
  let keep = $state(false);
  let page = $state(0);
  let busy = $state(false);
  let asking = $state(false);

  const KIND = { design: 'design', panel: 'panel', look: 'look', overlay: 'stream overlay' } as const;
  const newer = $derived(draft.round !== shown.round);
  const reading = $derived(readDraft(shown, designer.data, { keepDangerous: keep, gameActions: game, panels: designer.panels }));
  const over = $derived(reading.ok ? reading.over : null);
  const preview = $derived(reading.ok ? reading.preview : null);
  /** As it would be saved; what is drawn and compared. */
  const next = $derived(reading.ok ? applyDraft(reading, designer.data, !!reading.over) : null);
  const changes = $derived(next && over ? draftChanges(next, designer.data, designer.panels) : []);
  const removed = $derived(preview ? preview.panels.reduce((n, p) => n + p.removed.length, 0) : 0);
  const pages = $derived(next?.design?.pages ?? next?.overlay?.pages ?? []);
  const nowDesign = $derived(over && shown.kind === 'design' ? (designer.designs.find((d) => d.id === over.id) ?? null) : null);
  const nowOverlay = $derived(over && shown.kind === 'overlay' ? (designer.overlays.find((d) => d.id === over.id) ?? null) : null);
  const now = $derived(nowDesign ?? nowOverlay);
  /** The page there is now that goes with the one shown: by name, else by place. */
  const nowPage = $derived.by(() => {
    const name = pages[page]?.name;
    const i = now ? now.pages.findIndex((p) => p.name === name) : -1;
    return i >= 0 ? i : now && page < now.pages.length ? page : -1;
  });
  const nextPanels = $derived({ ...designer.panels, ...Object.fromEntries((next?.panels ?? []).map((x) => [x.id, { panel: x.panel }])) });
  const nextLooks = $derived({ ...designer.looks, ...Object.fromEntries((next?.looks ?? []).map((x) => [x.id, x.look])) });
  const name = $derived(preview?.name ?? shown.name);
  /** Nothing of the file is known, so nothing can be said about what it holds, and it is never written over. */
  const fileNewer = $derived(designer.data.state === 'newer');
  const cannotAdd = $derived(((shown.kind === 'design' && full) || (shown.kind === 'overlay' && !roomForOverlay(designer.data))) && !fileNewer);
  const dangerous = $derived(preview ? removed + preview.panels.reduce((n, p) => n + p.buttons.filter((b) => b.dangerous).length, 0) : 0);
  /** The kept version: a Replace of what the assistant wrote leaves it, any other takes its place. */
  const stays = $derived(!!over && keepsBefore(designer.data, over, shown.kind));
  const drops = $derived(over && !over.newer ? droppedBefore(designer.data, over, shown.kind) : null);

  function showNewer() {
    shown = draft;
    keep = false;
    page = 0;
    asking = false;
  }

  /** Throws `DesignerConflict` when the item changed under the player's eyes. */
  async function save(replace: boolean): Promise<void> {
    const r = reading;
    if (!r.ok || (replace && !r.over)) return;
    const { id, round, kind } = shown;
    const res = applyDraft(r, designer.data, replace);
    const staysKept = stays;
    const print = replace ? fingerprint(designer.data, r.over!) : '';
    let moved = false;
    try {
      await designer.change(
        replace ? replaceEdit(res, r.over!, kind) : addEdit(res),
        // A new overlay goes to a free place: another window may have taken it since.
        (l) => (replace ? fingerprint(l, r.over!) === print : !res.overlay || !Object.hasOwn(l.overlayDesigns ?? {}, res.overlay.id)),
        false,
        async (req) => {
          const v = await designDraftsApi.save({ id, round, saved_as: savedId(res), save: req });
          moved = !v;
          if (!v) throw new Error('moved');
          return v;
        },
      );
    } catch (e) {
      if (!moved) throw e;
      toast('info', 'Not saved', 'Your assistant handed in a newer version of this draft, or it is gone. Nothing was changed.');
      await drafts.load();
      return;
    }
    toast('success', replace ? `Replaced ${r.over!.name}` : `Saved ${r.preview.name}`, replace ? (staysKept ? 'Your own version from before is still kept: you can bring it back on this page.' : 'You can bring back the version before on this page.') : 'Added as new: nothing was written over.');
    await drafts.load();
    ondone();
  }

  async function run(replace: boolean) {
    busy = true;
    try {
      await save(replace);
    } catch (e) {
      if (e instanceof DesignerConflict && replace) asking = true;
      else if (e instanceof DesignerConflict) toast('info', 'Not saved', 'Another overlay was saved at the same moment. Try again.');
      else toast('error', 'Not saved', toContractError(e).message);
    } finally {
      busy = false;
    }
  }

  async function discard() {
    busy = true;
    try {
      const ok = await designDraftsApi.answer({ id: shown.id, round: shown.round, state: 'discarded' });
      if (!ok) toast('info', 'Not discarded', 'A newer version of this draft arrived.');
      await drafts.load();
      if (ok) ondone();
    } catch (e) {
      toast('error', 'Not discarded', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

<li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-3 p-3">
  <h3>
    <button type="button" class="focus-visible:ring-ring/60 flex w-full min-w-0 items-center gap-2 rounded-md text-left outline-none focus-visible:ring-2 pointer-coarse:min-h-11" data-draft-head aria-expanded={open} aria-controls="{uid}-body" onclick={() => (open = !open)}>
      <ChevronRight class={cn('size-4 shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
      <span class="min-w-0 text-[14px] font-semibold [overflow-wrap:anywhere]">{over ? `Change of ${over.name}` : shown.replaces && fileNewer ? `Change of ${name}` : `New ${KIND[shown.kind]}: ${name}`}</span>
      {#if shown.round > 1}<span class="text-muted-foreground shrink-0 text-[12px]">version {shown.round}</span>{/if}
    </button>
  </h3>
  <div id="{uid}-body" class="grid min-w-0 gap-3" hidden={!open}>
    {#if open}
      <div role="status" class="empty:hidden">
        {#if newer}
          <div class="border-primary/50 bg-primary/5 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border px-3 py-2 text-[13px]">
            <span class="min-w-40 flex-1">A newer version of this draft arrived. You still see the one before.</span>
            <Button size="sm" variant="outline" onclick={showNewer}>Show the newer version</Button>
          </div>
        {/if}
      </div>
      {#if !reading.ok}
        <p class="text-destructive flex items-start gap-1.5 text-[13px]"><CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> This draft cannot be read: {reading.error} Your assistant is told, and can hand it in again.</p>
      {:else if preview && next}
        {#if fileNewer}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Your designs file was made by a newer version of the app: this draft can be saved once the app is updated.</p>
        {:else if shown.replaces && !over}<p class="text-muted-foreground text-[12.5px]">It was a change of one of yours that is no longer there: it can be saved as new.</p>{/if}
        {#if pages.length > 1}
          <div class="flex flex-wrap items-center gap-1" role="group" aria-label="Page shown">
            {#each pages as p, i (p.id)}<Button size="xs" variant={i === page ? 'secondary' : 'ghost'} class="pointer-coarse:min-h-11" aria-pressed={i === page} onclick={() => (page = i)}>{p.name}</Button>{/each}
          </div>
        {/if}
        <div class={cn('grid min-w-0 gap-3', over && 'grid-cols-[repeat(auto-fit,minmax(min(100%,300px),1fr))]')}>
          {#if over}
            <figure class="grid min-w-0 content-start gap-1">
              <figcaption class="text-muted-foreground text-[12px]">Now</figcaption>
              {#if shown.kind === 'design' || shown.kind === 'overlay'}
                {#if now && nowPage >= 0}<DraftDrawing design={nowDesign} overlay={nowOverlay} page={nowPage} panels={designer.panels} looks={designer.looks} {sample} />
                {:else}<p class="text-muted-foreground rounded-md border border-dashed p-4 text-center text-[12.5px]">This page is new.</p>{/if}
              {:else}<DraftDrawing panel={shown.kind === 'panel' ? (designer.data.panels[over.id]?.panel ?? null) : null} look={shown.kind === 'look' ? (designer.data.looks[over.id] ?? null) : null} panels={designer.panels} looks={designer.looks} {sample} />{/if}
            </figure>
          {/if}
          <figure class="grid min-w-0 content-start gap-1">
            <figcaption class="text-muted-foreground text-[12px]">{over ? 'The draft' : 'With sample values'}{next.design ? ` · ${SHAPE_LABEL[next.design.hints.shape]}` : next.overlay ? ` · ${next.overlay.w} x ${next.overlay.h}` : ''}</figcaption>
            <DraftDrawing design={next.design} overlay={next.overlay} {page} panel={shown.kind === 'panel' ? (next.panels[0]?.panel ?? null) : null} look={shown.kind === 'look' ? (next.looks[0]?.look ?? null) : null} panels={nextPanels} looks={nextLooks} {sample} />
          </figure>
        </div>
        {#if shown.kind === 'overlay'}<p class="text-muted-foreground text-[12.5px]">Everybody who watches your stream sees it. Parts drawn faintly show only at times. {over ? 'CrimeStat and alert sounds stay as you set them.' : 'CrimeStat and alert sounds are off until you turn them on.'}</p>{/if}
        {#if over}
          <div>
            <h4 class="text-[12.5px] font-semibold">What changes</h4>
            {#if changes.length}<ul class="list-disc pl-4 text-[12.5px] [overflow-wrap:anywhere]">{#each changes as c, i (i)}<li>{c}</li>{/each}</ul>
            {:else}<p class="text-muted-foreground text-[12.5px]">Nothing: it is the same as yours.</p>{/if}
          </div>
        {/if}
        {#if preview.panels.length || preview.looks.length || preview.design?.missing.length || preview.overlay?.missing.length || preview.unreadable.length}
          <!-- It scrolls: the arrow keys need it in the tab order. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <section class="focus-visible:ring-ring/60 grid max-h-[45dvh] min-w-0 gap-3 overflow-y-auto rounded-md border p-3 outline-none focus-visible:ring-2" tabindex="0" aria-label="What it holds">
            {#if preview.design?.missing.length}<p class="text-warning text-[12.5px]">Panels that are not there: {preview.design.missing.join(', ')} (drawn as "missing" until then).</p>{/if}
            {#if preview.overlay?.missing.length}<p class="text-warning text-[12.5px]">Panels that are not there: {preview.overlay.missing.join(', ')} (they draw nothing).</p>{/if}
            {#each preview.unreadable as u, i (i)}<p class="text-warning text-[12.5px]">{u}</p>{/each}
            <ImportItems panels={preview.panels} looks={preview.looks} lookNote="It is saved as it is; it cannot be saved from the look editor until these are fixed." />
          </section>
        {/if}
        {#if dangerous}
          <p class="text-destructive flex items-start gap-1.5 text-[12.5px]" role="status"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {dangerous === 1 ? '1 dangerous button' : `${dangerous} dangerous buttons`} in this draft: {removed ? `left out unless you tick to keep ${dangerous === 1 ? 'it' : 'them'}` : 'kept, and saved with it'}.</p>
        {/if}
        {#if removed || keep}
          <label class="flex min-h-8 cursor-pointer items-start gap-2 text-[13px]">
            <input type="checkbox" class="mt-0.5 size-4 accent-current" bind:checked={keep} />
            <span>Keep the dangerous buttons (they still ask every time, naming the real action).</span>
          </label>
        {/if}
        {#if over?.newer}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Yours has parts made by a newer version of the app, which Replace would lose: save the draft as new.</p>{/if}
        {#each over?.shared ?? [] as s (s.name + s.by.join())}
          <p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> {s.name} is used by {s.by.join(', ')} too: Replace changes it there as well.</p>
        {/each}
        {#if drops}<p class="text-warning flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> One earlier version is kept: Replace drops the one of {drops.name} from {fmtDateTime(new Date(drops.at).toISOString())}.</p>
        {:else if stays}<p class="text-muted-foreground text-[12.5px]">Your own version from before your assistant's first change stays kept.</p>{/if}
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        {#if reading.ok}
          {#if over && !over.newer}<Button size="sm" class="pointer-coarse:min-h-11" disabled={busy || newer || !changes.length} onclick={() => (over!.stale ? (asking = true) : void run(true))}>Replace {over.name}</Button>{/if}
          <Button size="sm" class="pointer-coarse:min-h-11" variant={over && !over.newer ? 'outline' : 'default'} disabled={busy || newer || cannotAdd || fileNewer} onclick={() => void run(false)}>Save as new</Button>
        {/if}
        <ConfirmButton size="sm" variant="ghost" class="pointer-coarse:min-h-11" disabled={busy || newer} confirmLabel="Discard it?" onconfirm={() => void discard()}>Discard</ConfirmButton>
        {#if over && (shown.kind === 'design' || shown.kind === 'overlay')}<Button size="sm" variant="ghost" class="pointer-coarse:min-h-11" onclick={() => onedit(over!.id, shown.kind)}>Open yours in the Designer</Button>{/if}
        {#if cannotAdd}<span class="text-muted-foreground text-[12.5px]">No room for another {shown.kind === 'overlay' ? 'overlay' : 'design'}: delete one to save this as new.</span>{/if}
      </div>
    {/if}
  </div>
</li>

{#if over}
  <ActionDialog
    bind:open={asking}
    title="Replace {over.name}?"
    description="Your designs were saved after your assistant read this one, so the draft may not have your latest changes. {stays ? 'Your own version from before your assistant changed it stays kept.' : 'The version you have now can be brought back.'}"
    confirmLabel="Replace it"
    busyLabel="Replacing…"
    onconfirm={() => save(true)}
  />
{/if}
