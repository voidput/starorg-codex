<script lang="ts">
  /**
   * An assistant's draft on a display window (docs/plans/specs/mcp-cockpit-designs.md, "Show on a
   * display"): the strip that says so, in the app's own colours and never the draft's, and the
   * draft drawn for this screen. Every key in it is dead: the drawing is a preview in an `inert`
   * box, and Rust refuses this window's presses as well.
   */
  import type { Snippet } from 'svelte';
  import CustomPanel from './CustomPanel.svelte';
  import DesignPage from './DesignPage.svelte';
  import PlacePicker from './PlacePicker.svelte';
  import DraftDrawing from './DraftDrawing.svelte';
  import type { DesignDraft } from '@/lib/contract/designDrafts';
  import { createDraftView } from '@/lib/designer/draftView.svelte';
  import { missingLabel } from '@/lib/designer/packItems';
  import { SAMPLE_MAKER, lookFor, pageLook, panelFor, sampleValues, viewWin } from '@/lib/designer/viewer';
  import { mySlot } from '@/lib/displayWindow';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';

  let { draft, reading = false, bad, live, onstop, bar }: { /** It is there and being read. */ reading?: boolean; /** The last round that could be read; null: none yet. */ draft: DesignDraft | null; /** The current round when it cannot be read. */ bad: number | null; live: boolean; onstop: () => void; /** The display's own bar: move, mode, close. */ bar: Snippet } = $props();

  const uid = $props.id();
  const sample = sampleValues('ship', 40);
  const values = $derived(live ? undefined : sample);
  const places = viewPlaces(viewWin(mySlot()));
  const view = $derived(draft ? createDraftView({ shown: () => draft }) : null);
  const next = $derived(view?.next ?? null);
  let at = $state(0);
  const pages = $derived(view?.pages ?? []);
  const page = $derived(Math.min(at, Math.max(0, pages.length - 1)));
  const design = $derived(next?.design ?? null);
  const look = $derived(design && view ? pageLook(design, page, view.looks, SAMPLE_MAKER) : null);
  let w = $state(0);
  let h = $state(0);
  let tabs = $state<HTMLDivElement | null>(null);
  function key(e: KeyboardEvent) {
    const n = pages.length;
    const to = e.key === 'ArrowRight' ? Math.min(n - 1, page + 1) : e.key === 'ArrowLeft' ? Math.max(0, page - 1) : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : null;
    if (to === null) return;
    e.preventDefault();
    at = to;
    tabs?.querySelectorAll<HTMLElement>('[role="tab"]')[to]?.focus();
  }
</script>

<div class="bg-background text-foreground flex h-full min-h-0 flex-col" data-draft-on-display={draft?.round ?? ''}>
  {@render bar()}
  <div class="border-warning bg-card flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-y-2 px-3 py-1">
    <p class="min-w-0 flex-1 text-[15px] font-semibold" role="status"><span class="text-warning">DRAFT</span>{draft ? `, version ${draft.round}` : ''}. Keys do nothing.{#if bad !== null}<span class="font-normal"> Version {bad} cannot be read.</span>{/if}</p>
    {#if pages.length > 1}
      <div bind:this={tabs} role="tablist" tabindex="-1" aria-label="Pages of the draft" class="flex min-w-0 flex-wrap gap-2" onkeydown={key}>
        {#each pages as p, i (p.id)}<button type="button" role="tab" aria-selected={i === page} aria-controls="{uid}-p" tabindex={i === page ? 0 : -1} class={['focus-visible:ring-ring min-h-11 min-w-11 rounded-md border px-3 text-[13px] font-semibold outline-none focus-visible:ring-2', i === page ? 'bg-primary text-primary-foreground' : '']} onclick={() => (at = i)}>{p.name}</button>{/each}
      </div>
    {/if}
    {#if design?.pages[page] && view}<PlacePicker page={design.pages[page]} tabsOf={`${uid}|${design.pages[page].id}`} panelOf={(ref) => panelFor(ref, view.panels)} missing={(r) => missingLabel(design, r)} large />{/if}
    <button type="button" class="focus-visible:ring-ring hover:bg-accent min-h-11 min-w-20 rounded-md border px-4 text-[14px] font-semibold outline-none focus-visible:ring-2" onclick={onstop}>Stop</button>
  </div>
  <div id="{uid}-p" class="min-h-0 flex-1 overflow-hidden" inert bind:clientWidth={w} bind:clientHeight={h}>
    {#if reading && !next}<p class="grid h-full place-content-center p-6 text-center text-[15px]">Reading the draft…</p>
    {:else if !next || !view}<p class="grid h-full place-content-center p-6 text-center text-[15px]">This draft cannot be read. Your assistant can hand it in again.</p>
    {:else if design && look}
      <div class="h-full p-1.5" style:background={look.colour.bg}><DesignPage page={design.pages[page]!} {look} panelOf={(ref) => panelFor(ref, view.panels)} sample={values} input="view" preview hidePc={!places.on} missing={(r) => missingLabel(design, r)} tabsOf={`${uid}|${design.pages[page]!.id}`} /></div>
    {:else if next.overlay}<div class="grid h-full place-content-center" style:grid-template-columns="{w}px"><DraftDrawing overlay={next.overlay} {page} panels={view.panels} looks={view.looks} sample={values} max={Math.max(100, h - 8)} /></div>
    {:else if next.panels[0]}<div class="h-full p-1.5"><CustomPanel panel={next.panels[0].panel} look={lookFor('hud', view.looks)} sample={values} input="view" preview hidePc={!places.on} class="h-full" /></div>
    {/if}
  </div>
</div>
