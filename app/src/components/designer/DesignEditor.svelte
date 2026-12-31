<script lang="ts">
  /**
   * The screen design editor (docs/plans/specs/v2-panel-designer.md 5.4): a named set of pages
   * for one screen. Per design its shape (strip, wide, desk, tall, column), the input kind it is
   * made for (a hint only: the screen keeps its own) and its look; per page its panels, built-in
   * and yours, placed on the 24-column page grid, one arrangement per screen shape ("automatic"
   * until customised, Reset to go back), a panel may be left out of a shape. Preview frames show
   * the page on each named screen. Undo / Redo 50 steps; Save through the designer store.
   */
  import StageGrip from './StageGrip.svelte';
  import { stage } from '@/lib/designer/stageSize.svelte';
  import type { Sides } from '@/lib/cockpit/grid';
  import { onDestroy, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Copy from '@lucide/svelte/icons/copy';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Plus from '@lucide/svelte/icons/plus';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import Play from '@lucide/svelte/icons/play';
  import Pin from '@lucide/svelte/icons/pin';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import Undo from '@lucide/svelte/icons/undo';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import OverlayPartsList from './OverlayPartsList.svelte';
  import PageCanvas from './PageCanvas.svelte';
  import DesignPage from './DesignPage.svelte';
  import HeaderKeys from './HeaderKeys.svelte';
  import HeaderRow from './HeaderRow.svelte';
  import HeaderSelect from './HeaderSelect.svelte';
  import { defaultHeader, fitMicro, microParts } from '@/lib/designer/headers';
  import ShareDialog from './ShareDialog.svelte';
  import LookOptions from './LookOptions.svelte';
  import InstrumentOptions from './InstrumentOptions.svelte';
  import { inInstrument, parseInstrument } from '@/lib/designer/instrumentStyle';
  import PageLogicEditor from './PageLogicEditor.svelte';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import {
    MAX_PAGES,
    MAX_PAGE_PANELS,
    SCREEN_FRAMES,
    SHAPE_LABEL,
    addPage,
    addPanel,
    customiseShape,
    duplicateDesign,
    leaveOut,
    movePanel,
    nextPanelId,
    panelsIn,
    putBack,
    rangesFor,
    removePage,
    removePanel,
    renamePage,
    resetShape,
    stretchPanel,
    shapeArrangement,
    type Design,
  } from '@/lib/designer/designs';
  import { outline, peers, possibleParents, setParent, setShared, shiftPage, under } from '@/lib/designer/pageGroups';
  import { TAB_STRIP_PX, addTab, dropTab, openTab, shiftTab } from '@/lib/designer/placeTabs';
  import { openTabs } from '@/lib/designer/openTabs.svelte';
  import { MAX_TABS, SHAPE_SIZE } from '@/lib/designer/designs';
  import { SHAPES, INPUT_KINDS, type InputKind, type Shape } from '@/lib/designer/shapes';
  import { MAX_NAME, type Panel } from '@/lib/designer/panel';
  import { lookThere, missingLabel, shareDesign, withPackNames, type DesignShare } from '@/lib/designer/packItems';
  import { countUsed } from '@/lib/designer/partList';
  import { panelRows } from '@/lib/designer/panelTopic';
  import { copyName, freshId, sameJson } from '@/lib/designer/editor';
  import { designsOf, putDesign } from '@/lib/designer/layouts';
  import { lookFor, panelFor, sampleValues } from '@/lib/designer/viewer';
  import { viewHere } from '@/lib/designer/show';
  import { designer, DesignerConflict } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { cn } from '@/lib/utils';

  let { id, start, onclose, onduplicated }: { id: string | null; start: Design; onclose: () => void; onduplicated: (d: Design) => void } = $props();

  const uid = $props.id();
  let origin = $state.raw<Design>(untrack(() => start));
  let hist = $state.raw<History<Design>>(startHistory(untrack(() => start)));
  const d = $derived(hist.now);
  let savedId = $state<string | null>(untrack(() => id));
  let pi = $state(0);
  let shape = $state<Shape>(untrack(() => start.hints.shape));
  let selected = $state<string | null>(null);
  let say = $state('');
  let share = $state.raw<DesignShare | null>(null);
  let conflict = $state(false);
  let saving = $state(false);
  let dupOpen = $state(false);
  let dupName = $state('');
  let dupShape = $state<Shape>('tall');
  let previewInput = $state<InputKind>(untrack(() => start.made_for ?? 'pointer'));
  let canvas = $state<PageCanvas | null>(null);
  /** The header row of all displays, over every page of the previews too. */
  const header = $derived.by(() => {
    const id = defaultHeader(designer.data.headers);
    return id === null ? null : panelFor(id, designer.panels);
  });  const headerKeys = $derived(header && microParts(header));

  let winH = $state(typeof window === 'undefined' ? 800 : window.innerHeight);

  const page = $derived(d.pages[Math.min(pi, d.pages.length - 1)]!);
  const panelOf = (ref: string) => panelFor(ref, designer.panels);
  const missing = (ref: string) => missingLabel(d, ref);
  const ranges = $derived(rangesFor(page, (ref) => panelOf(ref)?.size ?? null));
  const arrangement = $derived(shapeArrangement(page, shape, ranges));
  const automatic = $derived(!page.forms[shape]);
  const left = $derived(page.panels.filter((p) => !arrangement.items.some((it) => it.p === p.id)));
  const look = $derived(inInstrument(lookFor(page.look ?? d.hints.look, designer.looks), d.hints.instrument));
  const sample = sampleValues('ship', 40);
  const dirty = $derived(savedId === null ? canUndo(hist) : !sameJson(d, origin));
  const DRAFT = 'This design';
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  const nameOf = (ref: string) => panelOf(ref)?.name ?? missing(ref);
  const names = (pid: string) => {
    const place = page.panels.find((p) => p.id === pid);
    return place ? panelsIn(place).map(nameOf).join(' / ') : missing('');
  };
  const catalogue = $derived(panelRows(designer.data.panels, designer.packItems));
  const onPage = $derived(countUsed(page.panels));

  function commit(next: Design | null, words = '', key: string | null = null): boolean {
    if (!next) {
      say = words || 'No room there: it would overlap another panel.';
      return false;
    }
    // The names of the pack items it uses, for the day their pack is gone.
    hist = record(hist, withPackNames(next, designer.packItems), key);
    if (words) say = words;
    return true;
  }

  // Pages in groups: their row, and this page moved in it. The page stays the one shown.
  const pageRows = $derived(outline(d.pages));
  const beside = $derived(peers(d.pages, page.id));
  const homes = $derived(possibleParents(d.pages, page.id));
  function pages(next: Design | null, words: string) {
    const id = page.id;
    if (next && commit(next, words)) pi = Math.max(0, next.pages.findIndex((p) => p.id === id));
  }

  // Several panels in one place. `tabFor`: the place the next pick from the list goes into.
  const sizeOf = (ref: string) => panelOf(ref)?.size ?? null;
  const scope = $derived(`edit ${uid}|${page.id}`);
  let tabFor = $state<string | null>(null);
  $effect(() => {
    if (tabFor !== null && tabFor !== selected) tabFor = null;
  });
  function addToPlace(ref: string) {
    const pid = tabFor!;
    const r = addTab(d, pi, shape, pid, ref, sizeOf, nameOf);
    if (!r.ok) {
      say = r.why;
      return;
    }
    commit(r.design, `${nameOf(ref)} added as a tab.`);
    openTabs.set(scope, pid, ref);
    tabFor = null;
  }
  /** The place's height on this shape's screen: a strip that is touched takes 44 px of it. */
  const placeH = (pid: string) => ((arrangement.items.find((it) => it.p === pid)?.h ?? 12) / 12) * SHAPE_SIZE[shape][1];

  function add(ref: string, p: Panel, at?: { x: number; y: number }) {
    if (tabFor !== null && !at) return addToPlace(ref);
    if (page.panels.length >= MAX_PAGE_PANELS) {
      say = `A page holds ${MAX_PAGE_PANELS} panels at most.`;
      return;
    }
    const pid = nextPanelId(page);
    let next = addPanel(d, pi, shape, ref, p.size.default, ranges, pid);
    if (!next) {
      say = `No room on this page for ${p.name}: make room, or add a page.`;
      return;
    }
    if (at) next = movePanel(next, pi, shape, pid, at.x, at.y, rangesFor(next.pages[pi]!, (r) => panelOf(r)?.size ?? null)) ?? next;
    commit(next, `Added ${p.name}.`);
    selected = pid;
  }
  const move = (pid: string, x: number, y: number) => commit(movePanel(d, pi, shape, pid, x, y, ranges), '', `mv-${pid}`) && ((say = `${names(pid)} moved.`), true);
  function size(pid: string, sides: Sides, dx: number, dy: number): boolean {
    const next = stretchPanel(d, pi, shape, pid, sides, dx, dy, ranges);
    const [lo, hi] = [ranges[pid]?.min ?? [1, 1], ranges[pid]?.max ?? [24, 12]];
    const ok = commit(next, next ? '' : `${names(pid)} goes from ${lo.join(' by ')} to ${hi.join(' by ')} cells, and its neighbours have no more room to give.`, `sz-${pid}`);
    const it = next?.pages[pi]?.forms[shape]?.find((x) => x.p === pid);
    if (ok && it) say = `${names(pid)}: ${it.w} by ${it.h} cells.`;
    return ok;
  }
  /** What the canvas may take: the height the player dragged, or what fits the window. */
  const stageH = $derived(stage.h ?? Math.max(220, Math.min(760, Math.round(winH * (stage.wide ? 0.62 : 0.52)))));

  // Catalogue drag onto the page (pointer events).
  let carry = $state<{ label: string; x: number; y: number } | null>(null);
  let pending: { sx: number; sy: number; ref: string; p: Panel; pid: number; touch: boolean } | null = null;
  let dragged = false;
  function grab(e: PointerEvent, ref: string, p: Panel) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    pending = { sx: e.clientX, sy: e.clientY, ref, p, pid: e.pointerId, touch: e.pointerType === 'touch' };
    dragged = false;
    window.addEventListener('pointermove', cMove);
    window.addEventListener('pointerup', cUp);
    window.addEventListener('pointercancel', cEnd);
  }
  function cMove(e: PointerEvent) {
    if (!pending || pending.pid !== e.pointerId) return;
    if (!carry && Math.hypot(e.clientX - pending.sx, e.clientY - pending.sy) < 6) return;
    // On touch the list scrolls up and down (touch-action: pan-y); a sideways drag carries.
    if (!carry && pending.touch && Math.abs(e.clientX - pending.sx) < Math.abs(e.clientY - pending.sy)) return cEnd();
    carry = { label: pending.p.name, x: e.clientX, y: e.clientY };
  }
  function cUp(e: PointerEvent) {
    const p = pending;
    if (p && carry) {
      dragged = true;
      // The click of this same press comes before a timer; a later one, by keyboard too, is a new pick.
      setTimeout(() => (dragged = false));
      const at = canvas?.cellAt(e.clientX, e.clientY);
      if (at) add(p.ref, p.p, at);
      else say = 'Dropped outside the page: nothing added.';
    }
    cEnd();
  }
  function cEnd() {
    pending = null;
    carry = null;
    window.removeEventListener('pointermove', cMove);
    window.removeEventListener('pointerup', cUp);
    window.removeEventListener('pointercancel', cEnd);
  }
  onDestroy(cEnd);

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest('input, textarea, select')) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) {
      e.preventDefault();
      hist = undo(hist);
    } else if ((k === 'z' && e.shiftKey) || k === 'y') {
      e.preventDefault();
      hist = redo(hist);
    }
  }

  async function save(force = false) {
    const before = origin;
    const all = designsOf(designer.data);
    if (savedId === null && all.designs.length + all.others.length >= 16) {
      toast('error', 'Not saved', 'You have 16 designs: delete one first.');
      return;
    }
    const value: Design = withPackNames({ ...d, id: savedId ?? freshId('design', all.designs.map((x) => x.id)) }, designer.packItems);
    saving = true;
    try {
      await designer.change((l) => putDesign(l, value), (fresh) => {
        const now = designsOf(fresh).designs.find((x) => x.id === value.id);
        return savedId === null ? !now : sameJson(now, before);
      }, force);
      origin = value;
      hist = { ...seal(hist), now: value };
      savedId = value.id;
      conflict = false;
      toast('success', `Saved ${value.name}`);
    } catch (e) {
      if (e instanceof DesignerConflict) conflict = true;
      else toast('error', 'Not saved', toContractError(e).message);
    } finally {
      saving = false;
    }
  }

  $effect(() => {
    if (!dirty) {
      if (app.draft?.label === DRAFT) app.draft = null;
      return;
    }
    app.draft = { label: DRAFT, save: async () => (await save(), !dirty), discard: () => (hist = startHistory(origin)) };
  });
  onDestroy(() => {
    if (app.draft?.label === DRAFT) app.draft = null;
  });
  function close() {
    if (dirty) {
      app.pending = { kind: 'leave', what: 'close the design editor', proceed: onclose };
      return;
    }
    onclose();
  }
  function viewLive() {
    if (savedId) viewHere(savedId);
  }
  function duplicateFor() {
    const all = designsOf(designer.data).designs;
    const copy = duplicateDesign(d, freshId('design', all.map((x) => x.id)), dupName.trim().slice(0, MAX_NAME) || copyName(d.name, all.map((x) => x.name)), dupShape);
    dupOpen = false;
    onduplicated(copy);
  }
</script>

<svelte:window onkeydown={onKey} bind:innerHeight={winH} />

<div class="dz grid gap-3">
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="ghost" size="sm" onclick={close}><ArrowLeft aria-hidden="true" /> Screens</Button>
    <label for="{uid}-name" class="sr-only">Design name</label>
    <Input id="{uid}-name" class="h-8 max-w-[14rem] text-[15px] font-semibold" value={d.name} maxlength={MAX_NAME} oninput={(e) => commit({ ...d, name: e.currentTarget.value.slice(0, MAX_NAME) || 'Design' }, '', 'name')} />
    {#if dirty}<span class="text-warning text-[12px]">unsaved</span>{/if}
    <span class="flex-1"></span>
    <Button variant="ghost" size="sm" disabled={!canUndo(hist)} onclick={() => (hist = undo(hist))}><Undo2 aria-hidden="true" /> Undo</Button>
    <Button variant="ghost" size="sm" disabled={!canRedo(hist)} onclick={() => (hist = redo(hist))}><Redo2 aria-hidden="true" /> Redo</Button>
    <Button variant="outline" size="sm" onclick={() => ((dupName = `${d.name}, ${shape === 'tall' ? 'wide' : 'tall'}`.slice(0, MAX_NAME)), (dupShape = shape === 'tall' ? 'wide' : 'tall'), (dupOpen = true))}><Copy aria-hidden="true" /> Copy for another screen</Button>
    <Button variant="outline" size="sm" onclick={() => (share = shareDesign(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems))}><Share2 aria-hidden="true" /> Share</Button>
    <Button variant="outline" size="sm" disabled={!savedId || dirty} title={!savedId || dirty ? 'Save first' : undefined} onclick={viewLive}><Play aria-hidden="true" /> View live</Button>
    <Button size="sm" disabled={saving || (!dirty && savedId !== null)} onclick={() => void save()}><Save aria-hidden="true" /> Save</Button>
  </div>

  <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Pages">
    <span class="text-muted-foreground mr-1 text-[12px] font-medium">Pages</span>
    {#each pageRows as { index: i, depth } (d.pages[i]!.id)}
      {@const p = d.pages[i]!}
      <button type="button" role="radio" aria-checked={pi === i} class={cn('focus-visible:ring-ring/60 rounded-md border px-2.5 py-1 text-[12.5px] outline-none focus-visible:ring-2', depth && 'border-dashed', pi === i ? 'border-primary bg-primary/10 font-semibold' : 'hover:bg-accent/50')} onclick={() => ((pi = i), (selected = null))}>{#if depth}<span aria-hidden="true" class="text-muted-foreground">&rsaquo;&nbsp;</span><span class="sr-only">Under {d.pages.find((x) => x.id === p.parent)?.name}: </span>{/if}{p.name} <span class="text-muted-foreground text-[11px]">{p.panels.length}</span>{#if p.shared}<Pin class="ml-1 inline size-3" aria-hidden="true" /><span class="sr-only">, always one press away</span>{/if}</button>
    {/each}
    <Button size="sm" variant="ghost" disabled={d.pages.length >= MAX_PAGES} onclick={() => { const n = addPage(d, `Page ${d.pages.length + 1}`); if (commit(n, 'Page added.')) pi = d.pages.length - 1; }}><Plus aria-hidden="true" /> Page</Button>
  </div>

  <div class="dz-shell" data-wide={stage.wide || undefined}>
    <aside class="dz-cat dz-box" aria-labelledby="{uid}-cat-h">
      <OverlayPartsList list={catalogue} place="cockpit" used={onPage} headingId="{uid}-cat-h" title="Panels" hint={tabFor === null ? 'Click to add, or drag onto the page.' : `Click one to add it as a tab beside ${names(tabFor)}.`} noun={['panel', 'panels']} ongrab={(e, c) => grab(e, c.ref, c.panel)} onpick={(c) => (dragged ? (dragged = false) : add(c.ref, c.panel))} />
    </aside>

    <section class="dz-main grid gap-3" aria-label="Page">
      <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Screen shape">
        {#each SHAPES as s (s)}
          <button type="button" role="radio" aria-checked={shape === s} class={cn('focus-visible:ring-ring/60 rounded-md border px-2.5 py-1 text-[12px] outline-none focus-visible:ring-2', shape === s ? 'border-primary bg-primary/10 font-semibold' : 'hover:bg-accent/50')} onclick={() => ((shape = s), (selected = null))}>
            {SHAPE_LABEL[s]} <span class="text-muted-foreground ml-1 text-[10.5px]">{page.forms[s] ? 'customised' : 'automatic'}</span>
          </button>
        {/each}
      </div>
      <div class="bg-muted/50 flex flex-wrap items-center gap-2 rounded-md px-3 py-2 text-[12.5px]">
        {#if automatic}
          <span class="min-w-0 flex-1">Automatic: {arrangement.from ? `reflowed from ${SHAPE_LABEL[arrangement.from]}` : 'nothing placed yet'}. Moving a panel makes it this shape's own.</span>
          <Button size="sm" variant="outline" onclick={() => commit(customiseShape(d, pi, shape, ranges), `${SHAPE_LABEL[shape]} customised.`)}>Customise</Button>
        {:else}
          <span class="min-w-0 flex-1">Customised for {SHAPE_LABEL[shape]}.</span>
          <Button size="sm" variant="outline" onclick={() => commit(resetShape(d, pi, shape), 'Back to automatic.')}><RotateCcw aria-hidden="true" /> Reset to automatic</Button>
        {/if}
      </div>
      <PageCanvas
        bind:this={canvas}
        {page}
        {shape}
        items={arrangement.items}
        {names}
        {look}
        {panelOf}
        {missing}
        input={previewInput}
        {sample}
        {selected}
        {ranges}
        maxHeight={stageH}
        tabsOf={scope}
        onselect={(s) => (selected = s)}
        onmove={move}
        onresize={size}
        onremove={(pid) => { commit(removePanel(d, pi, pid), `${names(pid)} taken off the page. Undo brings it back.`); selected = null; }}
      />
      <StageGrip height={stageH} />
      <p class="sr-only" aria-live="polite">{say}</p>
      <p class="text-muted-foreground min-h-[1.2em] text-[12px]" aria-hidden="true">{say}</p>
      {#if arrangement.dropped.length || left.length}
        <section class="dz-box p-2.5" aria-labelledby="{uid}-left-h">
          <h3 id="{uid}-left-h" class="mb-1 text-[13px] font-semibold">Not on this shape</h3>
          <ul class="grid gap-1">
            {#each left as p (p.id)}
              <li class="flex items-center gap-2 text-[12.5px]">
                <span class="min-w-0 flex-1 truncate">{names(p.id)}</span>
                <Button size="sm" variant="outline" onclick={() => commit(putBack(d, pi, shape, p.id, panelOf(p.panel)?.size.default ?? [6, 4], ranges), `${names(p.id)} put back.`)}><Undo aria-hidden="true" /> Put back</Button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <PageLogicEditor design={d} onchange={(l, key) => commit(l ? { ...d, logic: l } : (({ logic: _l, ...rest }) => rest)(d), '', key ?? null)} />

      <section class="dz-box grid gap-2 p-2.5" aria-labelledby="{uid}-frames-h">
        <div class="flex flex-wrap items-center gap-2">
          <h3 id="{uid}-frames-h" class="flex-1 text-[13px] font-semibold">On each screen</h3>
          <label class="text-[11.5px] font-medium" for="{uid}-header">Header row, all displays</label>
          <HeaderSelect id="{uid}-header" class="w-52" />
          <span class="text-[11.5px] font-medium">Preview as</span>
          <Segmented ariaLabel="Preview input" size="sm" bind:value={previewInput} options={INPUT_KINDS.map((k) => ({ id: k, label: k === 'view' ? 'View' : k[0]!.toUpperCase() + k.slice(1) }))} />
        </div>
        <ul class="flex flex-wrap items-end gap-3">
          {#each SCREEN_FRAMES as f (f.id)}
            <li class="grid gap-1">
              <div class="dz-frame" style:width="{(f.w / Math.max(f.w, f.h)) * 220}px" style:height="{(f.h / Math.max(f.w, f.h)) * 220}px">
                <div class="flex origin-top-left flex-col" style:width="{f.w}px" style:height="{f.h}px" style:transform="scale({220 / Math.max(f.w, f.h)})" inert>
                  {#if headerKeys}<div class="flex shrink-0 justify-end px-2 py-1.5"><HeaderKeys parts={fitMicro(headerKeys, f.w, previewInput === 'touch' ? 44 : 30)} {look} input={previewInput} preview /></div>{:else if header}<HeaderRow panel={header} {look} input={previewInput} {sample} w={f.w} h={f.h} preview />{/if}
                  <div class="min-h-0 flex-1"><DesignPage {page} {look} {panelOf} input={previewInput} {sample} gap={8} preview {missing} /></div>
                </div>
              </div>
              <span class="text-muted-foreground text-[11px]">{f.label}</span>
            </li>
          {/each}
        </ul>
      </section>
    </section>

    <aside class="dz-insp dz-box" aria-label="Selected panel">
      <div class="grid gap-2 p-3">
        {#if selected && page.panels.find((p) => p.id === selected)}
          {@render chosen(selected)}
        {:else}
          {@render settings()}
        {/if}
      </div>
    </aside>
  </div>
</div>

{#snippet settings()}
  <h3 class="text-[14px] font-semibold">Design</h3>
  <div class="grid gap-1">
    <label for="{uid}-shape" class="text-[12px] font-medium">Made for a screen shaped</label>
    <select id="{uid}-shape" class={sel} value={d.hints.shape} onchange={(e) => commit({ ...d, hints: { ...d.hints, shape: e.currentTarget.value as Shape } })}>
      {#each SHAPES as s (s)}<option value={s}>{SHAPE_LABEL[s]}</option>{/each}
    </select>
  </div>
  <div class="grid gap-1">
    <span class="text-[12px] font-medium">Made for</span>
    <Segmented ariaLabel="Made for" size="sm" value={d.made_for ?? 'pointer'} onchange={(v) => commit({ ...d, made_for: v })} options={INPUT_KINDS.map((k) => ({ id: k, label: k === 'view' ? 'View only' : k[0]!.toUpperCase() + k.slice(1) }))} />
    <p class="text-muted-foreground text-[11.5px]">A note for whoever imports it. Each screen keeps its own input kind.</p>
  </div>
  <div class="grid gap-1">
    <label for="{uid}-look" class="text-[12px] font-medium">Look</label>
    <select id="{uid}-look" class={sel} value={d.hints.look} onchange={(e) => commit({ ...d, hints: { ...d.hints, look: e.currentTarget.value } })}>
      <LookOptions current={d.hints.look} design={d} />
    </select>
    <label class="flex items-start gap-2 text-[12.5px]">
      <input type="checkbox" class="mt-0.5" checked={!!d.hints.follow_maker} onchange={(e) => commit({ ...d, hints: { shape: d.hints.shape, look: d.hints.look, ...(d.hints.instrument ? { instrument: d.hints.instrument } : {}), ...(e.currentTarget.checked ? { follow_maker: true } : {}) } })} />
      <span>Follow the ship's maker<span class="text-muted-foreground block text-[11.5px]">In a ship of a maker that has a look, the pages without a look of their own are drawn in it; otherwise in the look above.</span></span>
    </label>
    <label for="{uid}-inst" class="mt-1 text-[12px] font-medium">Instruments</label>
    <select id="{uid}-inst" class={sel} value={d.hints.instrument ?? ''} onchange={(e) => { const { instrument: _i, ...hints } = d.hints; const instrument = parseInstrument(e.currentTarget.value); commit({ ...d, hints: instrument ? { ...hints, instrument } : hints }); }}>
      <InstrumentOptions />
    </select>
    <p class="text-muted-foreground text-[11.5px]">The shape of gauges, bars, shields and scales, drawn in the colours of whatever theme is on.</p>
    {#if !lookThere(d.hints.look, designer.looks)}<p class="text-warning text-[11.5px]" role="status">{missingLabel(d, d.hints.look)}. Drawn in the HUD look until it is back or you pick another.</p>{/if}
  </div>
  <h3 class="mt-2 border-t pt-3 text-[14px] font-semibold">This page</h3>
  <p class="text-muted-foreground text-[12px]">{page.panels.length} of {MAX_PAGE_PANELS} panels. Select one on the page to size it, leave it out of this shape, or take it off the page.</p>
  <div class="grid gap-1">
    <label for="{uid}-pname" class="text-[12px] font-medium">Name</label>
    <Input id="{uid}-pname" value={page.name} maxlength={MAX_NAME} oninput={(e) => commit(renamePage(d, pi, e.currentTarget.value.slice(0, MAX_NAME) || `Page ${pi + 1}`), '', `pn-${pi}`)} />
  </div>
  <div class="grid gap-1">
    <label for="{uid}-plook" class="text-[12px] font-medium">Look</label>
    <select id="{uid}-plook" class={sel} value={page.look ?? ''} onchange={(e) => commit({ ...d, pages: d.pages.map((p, k) => (k === pi ? (e.currentTarget.value ? { ...p, look: e.currentTarget.value } : (({ look: _l, ...rest }) => rest)(p)) : p)) })}>
      <option value="">The design's look</option>
      <LookOptions current={page.look ?? ''} design={d} />
    </select>
    {#if page.look && !lookThere(page.look, designer.looks)}<p class="text-warning text-[11.5px]" role="status">{missingLabel(d, page.look)}. Drawn in the HUD look until it is back or you pick another.</p>{/if}
  </div>
  <div class="grid gap-1">
    <label for="{uid}-pparent" class="text-[12px] font-medium">Belongs under</label>
    <select id="{uid}-pparent" class={sel} value={page.parent ?? ''} disabled={!homes.length} onchange={(e) => { const to = e.currentTarget.value || null; pages(setParent(d, page.id, to), to ? `${page.name} is now under ${d.pages.find((p) => p.id === to)?.name}.` : `${page.name} is back in the main row.`); }}>
      <option value="">No page: in the main row</option>
      {#each homes as h (h.id)}<option value={h.id}>{h.name}</option>{/each}
    </select>
    <p class="text-muted-foreground text-[11.5px]">{under(d.pages, page.id).length ? 'Pages are under this one, so it stays in the main row.' : page.parent ? 'It shows as a tab once its page is open, and in the overview of all pages.' : 'A page under another leaves the main row of tabs.'}</p>
  </div>
  {#if !page.parent}
    <label class="flex items-start gap-2 text-[12.5px]">
      <input type="checkbox" class="mt-0.5" checked={!!page.shared} onchange={(e) => pages(setShared(d, page.id, e.currentTarget.checked), e.currentTarget.checked ? `${page.name} is always one press away.` : `${page.name} is in the row with the others.`)} />
      <span>Always one press away<span class="text-muted-foreground block text-[11.5px]">Its tab is always there, after the others. Opened, it stays until you go back.</span></span>
    </label>
  {/if}
  <div class="flex flex-wrap items-center gap-1">
    <Button size="sm" variant="outline" aria-label="Move page earlier" disabled={beside.indexOf(page.id) <= 0} onclick={() => pages(shiftPage(d, page.id, -1), `${page.name} moved earlier.`)}><ChevronLeft aria-hidden="true" /> Earlier</Button>
    <Button size="sm" variant="outline" aria-label="Move page later" disabled={beside.indexOf(page.id) >= beside.length - 1} onclick={() => pages(shiftPage(d, page.id, 1), `${page.name} moved later.`)}>Later <ChevronRight aria-hidden="true" /></Button>
    <Button size="sm" variant="ghost" disabled={d.pages.length <= 1} onclick={() => { commit(removePage(d, pi), 'Page removed. Undo brings it back.'); pi = Math.max(0, pi - 1); }}><Trash2 aria-hidden="true" /> Remove page</Button>
  </div>
{/snippet}

{#snippet chosen(pid: string)}
  {@const refs = panelsIn(page.panels.find((p) => p.id === pid)!)}
  {@const shown = openTab(refs, openTabs.get(scope, pid))}
  <h3 class="text-[14px] font-semibold">{names(pid)}</h3>
  <p class="text-muted-foreground text-[12px]">From {(ranges[pid]?.min ?? [1, 1]).join(" by ")} to {(ranges[pid]?.max ?? [24, 12]).join(" by ")} cells. Drag a side or corner to size it: its neighbours make room. Arrows move it, Shift and arrows resize it.</p>
  <section class="grid gap-1.5" aria-labelledby="{uid}-tabs-h">
    <h4 id="{uid}-tabs-h" class="text-[12px] font-medium">Tabs in this place</h4>
    {#if refs.length > 1}
      <ol class="grid gap-1">
        {#each refs as ref, i (ref)}
          <li class="flex items-center gap-1">
            <button type="button" aria-pressed={ref === shown} class={cn('focus-visible:ring-ring/60 min-w-0 flex-1 truncate rounded-md border px-2 py-1 text-left text-[12.5px] outline-none focus-visible:ring-2', ref === shown ? 'border-primary bg-primary/10 font-semibold' : 'hover:bg-accent/50')} title="Show {nameOf(ref)}" onclick={() => openTabs.set(scope, pid, ref)}>{nameOf(ref)}</button>
            <Button size="icon-sm" variant="ghost" aria-label="Move {nameOf(ref)} earlier" disabled={i === 0} onclick={() => commit(shiftTab(d, pi, pid, ref, -1), `${nameOf(ref)} moved earlier.`)}><ChevronLeft aria-hidden="true" /></Button>
            <Button size="icon-sm" variant="ghost" aria-label="Move {nameOf(ref)} later" disabled={i === refs.length - 1} onclick={() => commit(shiftTab(d, pi, pid, ref, 1), `${nameOf(ref)} moved later.`)}><ChevronRight aria-hidden="true" /></Button>
            <Button size="icon-sm" variant="ghost" aria-label="Remove the tab {nameOf(ref)}" onclick={() => commit(dropTab(d, pi, pid, ref), `${nameOf(ref)} taken out of this place. Undo brings it back.`)}><Trash2 aria-hidden="true" /></Button>
          </li>
        {/each}
      </ol>
      <p class="text-muted-foreground text-[11.5px]">The first opens at the start. The place takes the sizes all of them can take.</p>
      {#if placeH(pid) < TAB_STRIP_PX.touch * 3}<p class="text-warning text-[11.5px]">Low for tabs: they take {TAB_STRIP_PX.touch} px of it on a touch screen. Make it higher.</p>{/if}
    {:else}
      <p class="text-muted-foreground text-[11.5px]">Put more panels in this place, and pick between them with tabs.</p>
    {/if}
    {#if tabFor === pid}
      <p class="text-[12px]" role="status">Pick a panel from the list of panels: it becomes a tab here.</p>
      <Button size="sm" variant="outline" onclick={() => (tabFor = null)}>Cancel</Button>
    {:else}
      <Button size="sm" variant="outline" disabled={refs.length >= MAX_TABS} onclick={() => (tabFor = pid)}><Plus aria-hidden="true" /> Add a tab</Button>
    {/if}
  </section>
  <div class="grid gap-1.5">
    <Button size="sm" variant="outline" onclick={() => { commit(leaveOut(d, pi, shape, pid, ranges), `${names(pid)} left out of ${SHAPE_LABEL[shape]}.`); selected = null; }}><EyeOff aria-hidden="true" /> Leave out of {SHAPE_LABEL[shape].split(' ')[0]}</Button>
    <Button size="sm" variant="outline" onclick={() => { commit(removePanel(d, pi, pid), `${names(pid)} taken off the page. Undo brings it back.`); selected = null; }}><Trash2 aria-hidden="true" /> Take off the page</Button>
  </div>
{/snippet}

{#if carry}<div class="dz-carry" style:left="{carry.x}px" style:top="{carry.y}px" aria-hidden="true">{carry.label}</div>{/if}

<ShareDialog bind:file={share} what="this design" />

<Dialog.Root bind:open={dupOpen}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Duplicate for another screen</Dialog.Title>
      <Dialog.Description>A copy with the same pages and panels, for a screen of another shape. Its arrangements start from these.</Dialog.Description>
    </Dialog.Header>
    <div class="grid gap-1">
      <label for="{uid}-dn" class="text-[12px] font-medium">Name</label>
      <Input id="{uid}-dn" bind:value={dupName} maxlength={MAX_NAME} />
    </div>
    <div class="grid gap-1">
      <label for="{uid}-ds" class="text-[12px] font-medium">Screen shape</label>
      <select id="{uid}-ds" class={sel} bind:value={dupShape}>
        {#each SHAPES as s (s)}<option value={s}>{SHAPE_LABEL[s]}</option>{/each}
      </select>
    </div>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (dupOpen = false)}>Cancel</Button>
      <Button onclick={duplicateFor}><Copy aria-hidden="true" /> Duplicate</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={conflict}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Changed in another window</Dialog.Title>
      <Dialog.Description>This design was saved in another window since you opened it. Write yours over it, or keep theirs.</Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => { conflict = false; const t = designsOf(designer.data).designs.find((x) => x.id === savedId); if (t) { origin = t; hist = startHistory(t); } }}>Keep theirs</Button>
      <Button onclick={() => void save(true)}>Write mine over it</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
