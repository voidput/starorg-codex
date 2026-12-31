<script lang="ts">
  /**
   * The overlay design editor (docs/plans/specs/overlay-designer.md): a whole overlay, for the
   * stream and over the game, on a canvas the size of the stream or the monitor. Panels, built-in and yours, and the alerts in words are placed
   * freely (OverlayCanvas.svelte); each may show only while a rule holds and comes and goes with an
   * effect; pages follow what you do by the cockpit's page logic. Drawn with made-up values for a
   * moment you pick. Undo and redo, 50 steps; Save goes through the designer store. A picture to
   * line things up with stays in this window's memory: never saved, never served.
   */
  import StageGrip from './StageGrip.svelte';
  import { stage } from '@/lib/designer/stageSize.svelte';
  import { onDestroy, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Copy from '@lucide/svelte/icons/copy';
  import Image from '@lucide/svelte/icons/image';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import Plus from '@lucide/svelte/icons/plus';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import ArrangeButton from './ArrangeButton.svelte';
  import CanvasSize from './CanvasSize.svelte';
  import CockpitPicker from './CockpitPicker.svelte';
  import LookOptions from './LookOptions.svelte';
  import InstrumentOptions from './InstrumentOptions.svelte';
  import { parseInstrument } from '@/lib/designer/instrumentStyle';
  import OverlayCanvas from './OverlayCanvas.svelte';
  import OverlayDesignObs from './OverlayDesignObs.svelte';
  import OverlayPartsList from './OverlayPartsList.svelte';
  import PageLogicEditor from './PageLogicEditor.svelte';
  import RuleBuilder from './RuleBuilder.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import {
    EFFECTS,
    EFFECT_LABEL,
    MAX_OVERLAYS,
    MAX_OVERLAY_PAGES,
    MAX_PARTS,
    PART_SCALE,
    PART_SCALE_STEP,
    addOverlayPage,
    duplicateOverlayPage,
    forSize,
    freeOverlaySlot,
    hasAlerts,
    moveOverlayPage,
    orderPart,
    partName,
    patchPart,
    removeOverlayPage,
    type Effect,
    type OverlayDesign,
    type OverlayPart,
    type OverlaySlot,
    type PartRect,
  } from '@/lib/designer/overlayDesigns';
  import { panelRows } from '@/lib/designer/panelTopic';
  import { addOffer, placePart, sizePart, takeOffPart, type PartOffer } from '@/lib/designer/overlayEdit';
  import { gate, panelNeeds } from '@/lib/designer/partConditions';
  import { cockpitZones, coversZone } from '@/lib/designer/cockpitZones';
  import { cockpitGuide } from '@/lib/stores/cockpitGuide.svelte';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { otherSounds, overlaySample, partShows, sampleRules, withOwnItems } from '@/lib/designer/overlayUse';
  import { shareOverlay, type DesignShare } from '@/lib/designer/packItems';
  import { MAX_NAME } from '@/lib/designer/panel';
  import { copyName, sameJson } from '@/lib/designer/editor';
  import { putOverlayDesign } from '@/lib/designer/layouts';
  import { CONTEXT_LABEL, PREVIEW_T, SAMPLE_CONTEXTS, panelFor } from '@/lib/designer/viewer';
  import { ruleWords } from '@/lib/designer/ruleEdit';
  import { designer, DesignerConflict } from '@/lib/designer/store.svelte';
  import { overlayApi, type OverlayStatus } from '@/lib/contract/overlay';
  import type { MockSignalStep } from '@/lib/contract/mock-signals';
  import { showInGame } from '@/lib/showInGame';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { cn } from '@/lib/utils';

  let { slot, start, onclose, oncopy }: { /** Null: not saved yet. */ slot: OverlaySlot | null; start: OverlayDesign; onclose: () => void; /** A copy for another size, to open. */ oncopy: (d: OverlayDesign) => void } = $props();

  const uid = $props.id();
  let origin = $state.raw<OverlayDesign>(untrack(() => start));
  let hist = $state.raw<History<OverlayDesign>>(startHistory(untrack(() => start)));
  const d = $derived(hist.now);
  let saved = $state<OverlaySlot | null>(untrack(() => slot));
  let pi = $state(0);
  let selected = $state<string | null>(null);
  let say = $state('');
  let saving = $state(false);
  let conflict = $state(false);
  let share = $state.raw<DesignShare | null>(null);
  let inObs = $state.raw<OverlayDesign | null>(null);
  let step = $state<MockSignalStep>('ship');
  let warning = $state(false);
  let preview = $state<'all' | 'stream'>('all');
  let picture = $state<string | null>(null);
  let pictureInput = $state<HTMLInputElement | null>(null);
  let sizing = $state(false);
  let size = $state({ w: 1080, h: 1920, name: '' });
  let backdrop = $state<'space' | 'split' | 'checker'>('space');
  let status = $state.raw<OverlayStatus | null>(null);
  let canvas = $state<OverlayCanvas | null>(null);
  let winH = $state(typeof window === 'undefined' ? 800 : window.innerHeight);
  /** What the canvas may take: the height the player dragged, or what fits the window. */
  const stageH = $derived(stage.h ?? Math.max(260, Math.min(900, Math.round(winH * (stage.wide ? 0.68 : 0.58)))));

  const page = $derived(d.pages[Math.min(pi, d.pages.length - 1)]!);
  const at = $derived(d.pages.indexOf(page));
  const part = $derived(page.parts.find((p) => p.id === selected) ?? null);
  const sample = $derived(overlaySample(step, PREVIEW_T, warning ? ['alert.missile_incoming', 'alert.shields_low'] : []));
  const values = $derived(sampleRules(sample));
  /** Deleted in another window while it is open here: what is on the canvas is saved nowhere. */
  const gone = $derived(saved !== null && !saving && !designer.data.overlayDesigns[saved] && !designer.data.unread.overlayDesigns[saved]);
  const dirty = $derived(saved === null || gone || !sameJson(d, origin));
  /** A name field while it is typed in: an empty one stays empty until it is left. */
  let naming = $state<{ of: 'overlay' | 'page'; text: string } | null>(null);
  const panelOf = (ref: string) => panelFor(ref, designer.panels);
  const names = (p: OverlayPart) => partName(p, panelOf);
  /** The cockpit guides: drawn on this canvas only, never in the design. */
  const zones = $derived(cockpitGuide.guide ? cockpitZones(cockpitGuide.guide.ship, cockpitGuide.guide.fov, d) : []);
  const covering = $derived(zones.length ? page.parts.filter((p) => coversZone(p, zones)).map(names) : []);
  const others = $derived(otherSounds(saved, designer.overlays, status?.views ?? []));
  const DRAFT = 'This overlay';
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  const catalogue = $derived(panelRows(designer.data.panels, designer.packItems));
  /**
   * The Parts column's rows: the alerts in words, then every panel that can work now, with where it
   * comes from (lib/designer/partConditions.ts); the foot says when the others come back. The parts
   * already placed are not touched.
   */
  void partNeeds.ensure();
  const offered = $derived(gate([{ ref: null, name: 'Alerts in words', cells: [1, 1] as const, from: 'cards, only while an alert shows', needs: [] }, ...catalogue.map((c) => ({ ref: c.ref, name: c.name, cells: c.cells, from: c.from, topic: c.topic, needs: panelNeeds(c.panel) }))], (r) => r.needs, partNeeds.met));

  $effect(() => {
    let live = true;
    overlayApi
      .status()
      .then((s) => live && (status = s))
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  function commit(next: OverlayDesign, words = '', key: string | null = null) {
    hist = record(hist, next, key);
    if (words) say = words;
  }
  function add(it: PartOffer, where?: { x: number; y: number }) {
    const r = addOffer(d, at, it, where);
    say = r.say;
    if (!r.design) return;
    commit(r.design);
    selected = r.id;
  }
  function place(id: string, r: PartRect, how: 'move' | 'size', scale?: number) {
    const n = placePart(d, at, id, r, names, scale);
    commit(n.design, n.say, `${how}-${at}-${id}`);
  }
  /** The Size field, in percent: the part's own size, its box with it. */
  function sized(v: string) {
    const n = Number(v);
    if (!part || !Number.isFinite(n) || n <= 0) return;
    const r = sizePart(d, at, part.id, n / 100, names);
    if (r) commit(r.design, r.say);
  }
  function takeOff(id: string) {
    const n = takeOffPart(d, at, id, names);
    commit(n.design, n.say);
    selected = null;
  }
  const px = (k: 'x' | 'y' | 'w' | 'h') => Math.round(part![k] * (k === 'x' || k === 'w' ? d.w : d.h));
  function typed(k: 'x' | 'y' | 'w' | 'h', v: string) {
    const n = Number(v);
    if (!part || !Number.isFinite(n)) return;
    commit(patchPart(d, at, part.id, { [k]: Math.max(0, Math.min(1, n / (k === 'x' || k === 'w' ? d.w : d.h))) }));
  }
  function setLook(ref: string) {
    commit({ ...d, pages: d.pages.map((p, k) => (k === at ? (ref ? { ...p, look: ref } : (({ look: _l, ...rest }) => rest)(p)) : p)) });
  }

  // A panel dragged from the list onto the canvas (pointer events).
  let carry = $state<{ label: string; x: number; y: number } | null>(null);
  let pending: { sx: number; sy: number; it: PartOffer; pid: number; touch: boolean } | null = null;
  let dragged = false;
  function grab(e: PointerEvent, it: PartOffer) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    pending = { sx: e.clientX, sy: e.clientY, it, pid: e.pointerId, touch: e.pointerType === 'touch' };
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
    carry = { label: pending.it.name, x: e.clientX, y: e.clientY };
  }
  function cUp(e: PointerEvent) {
    const p = pending;
    if (p && carry) {
      dragged = true;
      // The click of this same press comes before a timer; a later one, by keyboard too, is a new pick.
      setTimeout(() => (dragged = false));
      const where = canvas?.pointAt(e.clientX, e.clientY);
      if (where) add(p.it, where);
      else say = 'Dropped outside the canvas: nothing added.';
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

  function onKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    if (t?.closest('input, textarea, select') || !(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) {
      e.preventDefault();
      hist = undo(hist);
    } else if ((k === 'z' && e.shiftKey) || k === 'y') {
      e.preventDefault();
      hist = redo(hist);
    }
  }

  async function save(force = false): Promise<OverlayDesign | null> {
    const before = origin;
    const target = saved ?? freeOverlaySlot(designer.data.overlayDesigns, designer.data.unread.overlayDesigns);
    if (!target) {
      toast('error', 'Not saved', `You have ${MAX_OVERLAYS} overlays: delete one first.`);
      return null;
    }
    if (!force && saved && !sameJson(designer.data.overlayDesigns[saved], before)) {
      conflict = true;
      return null;
    }
    saving = true;
    try {
      const mine = d;
      let done = mine;
      let copied: string[] = [];
      await designer.change(
        (l) => {
          const r = withOwnItems(designer.data, l, { ...mine, id: target }, { panels: designer.panels, looks: designer.looks });
          done = r.design;
          copied = r.copied;
          return putOverlayDesign(r.parts, target, r.design);
        },
        (fresh) => {
          const now = fresh.overlayDesigns[target];
          return saved === null ? !now : sameJson(now, before);
        },
        force,
      );
      // As the file holds it now, so a later look at the file finds the same.
      done = designer.data.overlayDesigns[target] ?? done;
      origin = done;
      hist = { ...seal(hist), now: done };
      saved = target;
      conflict = false;
      toast('success', `Saved ${done.name}`, copied.length ? `Copied into yours: ${copied.join(', ')}.` : null);
      return done;
    } catch (e) {
      if (e instanceof DesignerConflict) conflict = true;
      else toast('error', 'Not saved', toContractError(e).message);
      return null;
    } finally {
      saving = false;
    }
  }
  /** Saved from elsewhere (Arrange on screen, another window) with nothing unsaved here: this editor goes on from it. */
  $effect(() => {
    const now = saved ? designer.data.overlayDesigns[saved] : undefined;
    if (!now) return;
    untrack(() => {
      if (saving || dirty || sameJson(now, origin)) return;
      hist = record(seal(hist), now);
      origin = now;
    });
  });
  /** Arrange on screen works on what is saved. */
  const savedNow = async () => (dirty ? await save() : origin)?.id ?? null;
  /** Add to OBS: what is saved is what the source shows, so unsaved edits are saved first. */
  async function addToObs() {
    const now = dirty ? await save() : origin;
    if (now) inObs = now;
  }
  /** Show in game: the window reads what is saved, so unsaved edits are saved first here too. */
  async function toGame() {
    const now = dirty ? await save() : origin;
    if (now) await showInGame(now);
  }
  function copyForSize() {
    sizing = false;
    oncopy({ ...forSize(d, size.w, size.h), id: 'overlay', name: size.name.trim().slice(0, MAX_NAME) || copyName(d.name, designer.overlays.map((x) => x.name)) });
  }

  /** A picture to line things up with, read into this window's memory only. */
  function pickPicture(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = '';
    if (!f) return;
    if (!f.type.startsWith('image/') || f.size > 30 * 1024 * 1024) {
      toast('error', 'Not a picture to use', 'A picture file of 30 MB at most.');
      return;
    }
    const r = new FileReader();
    r.onload = () => (picture = typeof r.result === 'string' ? r.result : null);
    r.readAsDataURL(f);
  }

  $effect(() => {
    if (!dirty) {
      if (app.draft?.label === DRAFT) app.draft = null;
      return;
    }
    app.draft = { label: DRAFT, save: async () => !!(await save()), discard: () => ((hist = startHistory(origin)), (saved === null || gone) && (app.draft = null)) };
  });
  onDestroy(() => {
    cEnd();
    if (app.draft?.label === DRAFT) app.draft = null;
  });
  /** Deleted elsewhere: this one as a new overlay, or not at all. */
  function saveAsNew() {
    conflict = false;
    saved = null;
    void save();
  }
  function letGo() {
    conflict = false;
    app.draft = null;
    onclose();
  }
  function close() {
    if (dirty) app.pending = { kind: 'leave', what: 'close the overlay editor', proceed: onclose };
    else onclose();
  }
</script>

<svelte:window onkeydown={onKey} bind:innerHeight={winH} />

<div class="dz grid gap-3" data-overlay-editor>
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="ghost" size="sm" onclick={close}><ArrowLeft aria-hidden="true" /> Overlays</Button>
    <label for="{uid}-name" class="sr-only">Overlay name</label>
    <Input id="{uid}-name" class="h-8 max-w-[14rem] text-[15px] font-semibold" value={naming?.of === 'overlay' ? naming.text : d.name} maxlength={MAX_NAME} oninput={(e) => { const text = e.currentTarget.value.slice(0, MAX_NAME); naming = { of: 'overlay', text }; commit({ ...d, name: text || 'Overlay' }, '', 'name'); }} onblur={() => (naming = null)} />
    {#if dirty}<span class="text-warning text-[12px]">unsaved</span>{/if}
    <span class="flex-1"></span>
    <Button variant="ghost" size="sm" disabled={!canUndo(hist)} onclick={() => (hist = undo(hist))}><Undo2 aria-hidden="true" /> Undo</Button>
    <Button variant="ghost" size="sm" disabled={!canRedo(hist)} onclick={() => (hist = redo(hist))}><Redo2 aria-hidden="true" /> Redo</Button>
    <Button variant="outline" size="sm" onclick={() => ((size = { w: d.w > d.h ? 1080 : 1920, h: d.w > d.h ? 1920 : 1080, name: copyName(d.name, designer.overlays.map((x) => x.name)) }), (sizing = true))}><Copy aria-hidden="true" /> Copy for another size</Button>
    <Button variant="outline" size="sm" onclick={() => (share = shareOverlay(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems))}><Share2 aria-hidden="true" /> Share</Button>
    <ArrangeButton slot={saved} name={d.name} disabled={saving} title={dirty ? 'Saves your changes first' : undefined} ready={savedNow} />
    <Button variant="outline" size="sm" disabled={saving} onclick={() => void addToObs()}>Add to OBS</Button>
    <Button variant="outline" size="sm" disabled={saving} title={dirty ? 'Saves your changes first' : undefined} onclick={() => void toGame()}><MonitorUp aria-hidden="true" /> {dirty ? 'Save and show in game' : 'Show in game'}</Button>
    <Button size="sm" disabled={saving || !dirty} onclick={() => void save()}><Save aria-hidden="true" /> Save</Button>
  </div>

  <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Pages">
    <span class="text-muted-foreground mr-1 text-[12px] font-medium">Pages</span>
    {#each d.pages as p, i (p.id)}
      <button type="button" role="radio" aria-checked={at === i} class={cn('focus-visible:ring-ring/60 rounded-md border px-2.5 py-1 text-[12.5px] outline-none focus-visible:ring-2', at === i ? 'border-primary bg-primary/10 font-semibold' : 'hover:bg-accent/50')} onclick={() => ((pi = i), (selected = null))}>{p.name} <span class="text-muted-foreground text-[11px]">{p.parts.length}</span></button>
    {/each}
    <Button size="sm" variant="ghost" disabled={d.pages.length >= MAX_OVERLAY_PAGES} onclick={() => { commit(addOverlayPage(d), 'Page added.'); pi = d.pages.length - 1; selected = null; }}><Plus aria-hidden="true" /> Page</Button>
    <Button size="sm" variant="ghost" disabled={d.pages.length >= MAX_OVERLAY_PAGES} onclick={() => { commit(duplicateOverlayPage(d, at), 'Page duplicated.'); pi = at + 1; selected = null; }}><Copy aria-hidden="true" /> Duplicate page</Button>
  </div>

  <div class="dz-shell" data-wide={stage.wide || undefined}>
    <aside class="dz-cat dz-box" aria-labelledby="{uid}-cat-h">
      <OverlayPartsList list={offered.offered} foot={offered.foot} place="overlay" headingId="{uid}-cat-h" hint="Click to add, or drag onto the canvas. A button draws as its lamp: nothing on a stream presses." ongrab={grab} onpick={(it) => (dragged ? (dragged = false) : add(it))} />
    </aside>

    <section class="dz-main grid gap-3" aria-label="Canvas">
      <div class="flex flex-wrap items-center gap-2 text-[12px]">
        <label class="flex items-center gap-1.5">Drawn for
          <select class={cn(sel, 'w-auto')} bind:value={step}>
            {#each SAMPLE_CONTEXTS as c (c)}<option value={c}>{CONTEXT_LABEL[c]}</option>{/each}
          </select>
        </label>
        <label class="flex items-center gap-1.5"><input type="checkbox" class="size-4" bind:checked={warning} /> with a warning</label>
        <Segmented ariaLabel="Parts drawn" size="sm" bind:value={preview} options={[{ id: 'all', label: 'All parts', hint: 'A part that would not show now is drawn faintly' }, { id: 'stream', label: 'As on stream' }]} />
        <span class="flex-1"></span>
        {#if !picture}
          <Segmented
            ariaLabel="Backdrop"
            size="sm"
            bind:value={backdrop}
            options={[
              { id: 'space', label: 'Space', hint: 'Dark space backdrop' },
              { id: 'split', label: 'Bright / dark', hint: 'Check legibility over bright glare and dark space' },
              { id: 'checker', label: 'Checker' },
            ]}
          />
        {/if}
        <input bind:this={pictureInput} type="file" accept="image/*" class="sr-only" aria-label="Picture behind the canvas" onchange={pickPicture} />
        {#if picture}
          <Button size="sm" variant="ghost" onclick={() => (picture = null)}>Remove the picture</Button>
        {:else}
          <Button size="sm" variant="outline" title="Only here, to line things up: never saved, never on stream" onclick={() => pictureInput?.click()}><Image aria-hidden="true" /> Picture behind…</Button>
        {/if}
      </div>
      <CockpitPicker canvas={d} class={cn(sel, 'w-auto')} />
      <OverlayCanvas
        bind:this={canvas}
        design={d}
        page={at}
        {names}
        {sample}
        hidden={preview === 'all' ? 'faint' : 'gone'}
        {selected}
        {picture}
        {backdrop}
        {zones}
        maxHeight={stageH}
        onselect={(s) => (selected = s)}
        onplace={place}
        onremove={takeOff}
      />
      <StageGrip height={stageH} />
      {#if covering.length}<p class="text-muted-foreground text-[12px]" role="status" data-cockpit-covered>Over the cockpit's own instruments: {covering.join(', ')}.</p>{/if}
      <p class="sr-only" aria-live="polite">{say}</p>
      <p class="text-muted-foreground min-h-[1.2em] text-[12px]" aria-hidden="true">{say || `${d.w} x ${d.h}, drawn with made-up values. The backdrop is not part of the overlay: that area is see-through on stream and over the game.`}</p>

      <PageLogicEditor design={d} surface="overlay" onchange={(l, key) => commit(l ? { ...d, logic: l } : (({ logic: _l, ...rest }) => rest)(d), '', key ?? null)} />
    </section>

    <aside class="dz-insp dz-box" aria-label={part ? 'Selected part' : 'Overlay settings'}>
      <div class="grid gap-2 p-3">
        {#if part}{@render chosen(part)}{:else}{@render settings()}{/if}
      </div>
    </aside>
  </div>
</div>

{#snippet settings()}
  <h3 class="text-[14px] font-semibold">Overlay</h3>
  <CanvasSize id={uid} w={d.w} h={d.h} onchange={(w, h) => commit(forSize(d, w, h), `${w} by ${h} pixels.`)} />
  <p class="text-muted-foreground text-[11.5px]">What you place the parts on, for both uses. Over the game: take your monitor's size, and the parts reach its corners. In OBS it is the Browser Source's size: take your stream's.</p>
  <div class="grid gap-1">
    <label for="{uid}-look" class="text-[12px] font-medium">Theme or look</label>
    <select id="{uid}-look" class={sel} value={d.look} onchange={(e) => commit({ ...d, look: e.currentTarget.value })}>
      <LookOptions current={d.look} />
    </select>
    <label class="flex items-start gap-2 text-[12.5px]">
      <input type="checkbox" class="mt-0.5" checked={!!d.follow_maker} onchange={(e) => { const { follow_maker: _f, ...rest } = d; commit(e.currentTarget.checked ? { ...rest, follow_maker: true } : rest); }} />
      <span>Follow the ship's maker<span class="text-muted-foreground block text-[11.5px]">In a ship of a maker that has a look, the pages without a look of their own are drawn in it.</span></span>
    </label>
    <label for="{uid}-inst" class="mt-1 text-[12px] font-medium">Instruments</label>
    <select id="{uid}-inst" class={sel} value={d.instrument ?? ''} onchange={(e) => { const { instrument: _i, ...rest } = d; const instrument = parseInstrument(e.currentTarget.value); commit(instrument ? { ...rest, instrument } : rest); }}>
      <InstrumentOptions />
    </select>
    <p class="text-muted-foreground text-[11.5px]">The shape of gauges, bars, shields and scales, drawn in the colours of whatever theme is on.</p>
  </div>
  <div class="grid gap-2 border-t pt-2">
    <label class="flex items-start gap-2 text-[12.5px]">
      <input type="checkbox" class="mt-0.5" checked={d.crime_stat} onchange={(e) => commit({ ...d, crime_stat: e.currentTarget.checked })} />
      <span>Show CrimeStat on stream<span class="text-muted-foreground block text-[11.5px]">Off by default. Names, places you own and your wallet are never on an overlay.</span></span>
    </label>
    <label class="flex items-start gap-2 text-[12.5px]">
      <input type="checkbox" class="mt-0.5" checked={d.sound} onchange={(e) => commit({ ...d, sound: e.currentTarget.checked })} />
      <span>Play alert sounds in the overlay<span class="text-muted-foreground block text-[11.5px]">The sounds of the alerts it shows, through OBS. Off by default.</span></span>
    </label>
    {#if d.sound && !hasAlerts(d)}<p class="text-muted-foreground text-[11.5px]">No page shows the alerts, so nothing plays: add Alerts in words.</p>{/if}
    {#if d.sound && hasAlerts(d) && others.length}<p class="text-warning text-[11.5px]" role="status" data-other-sound>Plays alert sounds already: {others.join(', ')}. With both in one scene each alert is heard twice.</p>{/if}
  </div>
  <h3 class="mt-1 border-t pt-3 text-[14px] font-semibold">This page</h3>
  <p class="text-muted-foreground text-[12px]">{page.parts.length} of {MAX_PARTS} parts. Select one on the canvas to size it or to say when it shows.</p>
  {#if page.parts.length}
    <ul class="grid gap-0.5 text-[12.5px]" aria-label="Parts, the top one first">
      {#each [...page.parts].reverse() as p (p.id)}<li><button type="button" class="hover:bg-accent/50 focus-visible:ring-ring/60 w-full truncate rounded px-1.5 py-0.5 text-left outline-none focus-visible:ring-2" onclick={() => (selected = p.id)}>{names(p)}{p.show ? ' (by a rule)' : ''}</button></li>{/each}
    </ul>
  {/if}
  <div class="grid gap-1">
    <label for="{uid}-pname" class="text-[12px] font-medium">Name</label>
    <Input id="{uid}-pname" value={naming?.of === 'page' ? naming.text : page.name} maxlength={MAX_NAME} oninput={(e) => { const text = e.currentTarget.value.slice(0, MAX_NAME); naming = { of: 'page', text }; commit({ ...d, pages: d.pages.map((p, k) => (k === at ? { ...p, name: text || `Page ${at + 1}` } : p)) }, '', `pn-${at}`); }} onblur={() => (naming = null)} />
  </div>
  <div class="grid gap-1">
    <label for="{uid}-plook" class="text-[12px] font-medium">Look</label>
    <select id="{uid}-plook" class={sel} value={page.look ?? ''} onchange={(e) => setLook(e.currentTarget.value)}>
      <option value="">The overlay's look</option>
      <LookOptions current={page.look ?? ''} />
    </select>
  </div>
  <div class="flex flex-wrap items-center gap-1">
    <Button size="sm" variant="outline" aria-label="Move page earlier" disabled={at === 0} onclick={() => { commit(moveOverlayPage(d, at, -1)); pi = at - 1; }}><ChevronLeft aria-hidden="true" /> Earlier</Button>
    <Button size="sm" variant="outline" aria-label="Move page later" disabled={at >= d.pages.length - 1} onclick={() => { commit(moveOverlayPage(d, at, 1)); pi = at + 1; }}>Later <ChevronRight aria-hidden="true" /></Button>
    <Button size="sm" variant="ghost" disabled={d.pages.length <= 1} onclick={() => { const k = at; commit(removeOverlayPage(d, k), 'Page removed. Undo brings it back.'); pi = Math.max(0, k - 1); }}><Trash2 aria-hidden="true" /> Remove page</Button>
  </div>
{/snippet}

{#snippet chosen(p: OverlayPart)}
  {@const i = page.parts.indexOf(p)}
  <h3 class="text-[14px] font-semibold">{names(p)}</h3>
  <p class="text-muted-foreground text-[12px]">A corner scales it, text too; a side sizes its box. Shift on a corner sizes the box only; hold Alt while dragging to place it freely. Arrows move it 10 px, with Alt 1 px; Shift and arrows size the box.</p>
  <div class="grid grid-cols-2 gap-2">
    {#each [['x', 'From the left'], ['y', 'From the top'], ['w', 'Width'], ['h', 'Height']] as const as [k, label] (k)}
      <label class="grid gap-1 text-[11.5px] font-medium">{label} (px)<Input type="number" min="0" value={px(k)} onchange={(e) => typed(k, e.currentTarget.value)} /></label>
    {/each}
    <label class="grid gap-1 text-[11.5px] font-medium">Size (%)<Input type="number" min={PART_SCALE[0] * 100} max={PART_SCALE[1] * 100} step={PART_SCALE_STEP * 100} value={Math.round((p.scale ?? 1) * 100)} aria-describedby="{uid}-size-hint" data-part-size onchange={(e) => sized(e.currentTarget.value)} /></label>
    <p id="{uid}-size-hint" class="text-muted-foreground self-end text-[11.5px]">Panel and text together; the box follows.</p>
  </div>
  {#if !p.alerts}
    <label class="flex items-start gap-2 text-[12px]"><input type="checkbox" class="mt-0.5" checked={!!p.bare} data-part-bare onchange={(e) => commit(patchPart(d, at, p.id, { bare: e.currentTarget.checked }))} /><span><span class="font-medium">No box</span><span class="text-muted-foreground block text-[11.5px]">Without title and background. Words and scales get an outline, so they read over the game.</span></span></label>
  {/if}
  <div class="grid gap-1">
    <span class="text-[12px] font-medium">Comes and goes with</span>
    <Segmented ariaLabel="Comes and goes with" size="sm" value={p.effect} onchange={(v: Effect) => commit(patchPart(d, at, p.id, { effect: v }))} options={EFFECTS.map((e) => ({ id: e, label: EFFECT_LABEL[e] }))} />
  </div>
  <div class="grid gap-1">
    <span class="text-[12px] font-medium">Shows while</span>
    <RuleBuilder label="{names(p)}: shows while" rule={p.show} values={sample} onchange={(show) => commit(patchPart(d, at, p.id, { show }))} />
    {#if p.show}<p class="text-muted-foreground text-[11.5px]" data-part-now>{ruleWords(p.show)}. {partShows(p, values) ? 'It shows' : 'It does not show'} with the values drawn now.</p>{/if}
    {#if p.alerts}<p class="text-muted-foreground text-[11.5px]">Empty while there is no alert. It shows alerts of Warning and up while Notifications are on: no session alerts (server, ping, connection), none that name a place, and CrimeStat ones only with Show CrimeStat on stream ticked.</p>{/if}
  </div>
  <div class="flex flex-wrap gap-1.5">
    <Button size="sm" variant="outline" disabled={i >= page.parts.length - 1} onclick={() => commit(orderPart(d, at, p.id, 1), `${names(p)} moved over the next part.`)}>Bring forward</Button>
    <Button size="sm" variant="outline" disabled={i <= 0} onclick={() => commit(orderPart(d, at, p.id, -1), `${names(p)} moved under the part before.`)}>Send back</Button>
    <Button size="sm" variant="ghost" onclick={() => takeOff(p.id)}><Trash2 aria-hidden="true" /> Take off</Button>
  </div>
{/snippet}

{#if carry}<div class="dz-carry" style:left="{carry.x}px" style:top="{carry.y}px" aria-hidden="true">{carry.label}</div>{/if}

<ShareDialog bind:file={share} what="this overlay" />
<OverlayDesignObs bind:design={inObs} {status} />

<Dialog.Root bind:open={sizing}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Copy for another size</Dialog.Title>
      <Dialog.Description>A copy for a canvas of another size: each part keeps its proportions and its corner or middle.</Dialog.Description>
    </Dialog.Header>
    <div class="grid gap-1">
      <label for="{uid}-sn" class="text-[12px] font-medium">Name</label>
      <Input id="{uid}-sn" bind:value={size.name} maxlength={MAX_NAME} />
    </div>
    <CanvasSize id="{uid}-copy" w={size.w} h={size.h} onchange={(w, h) => (size = { ...size, w, h })} />
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (sizing = false)}>Cancel</Button>
      <Button onclick={copyForSize}><Copy aria-hidden="true" /> Copy</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={conflict}>
  <Dialog.Content class="sm:max-w-md">
    {#if gone}
    <Dialog.Header>
      <Dialog.Title>Deleted in another window</Dialog.Title>
      <Dialog.Description>This overlay was deleted in another window. Save what you have here as a new overlay, or close it.</Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={letGo}>Close without saving</Button>
      <Button onclick={saveAsNew}>Save as new</Button>
    </Dialog.Footer>
    {:else}
    <Dialog.Header>
      <Dialog.Title>Changed in another window</Dialog.Title>
      <Dialog.Description>This overlay was saved in another window since you opened it. Write yours over it, or keep theirs.</Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => { conflict = false; const t = saved ? designer.data.overlayDesigns[saved] : undefined; if (t) { origin = t; hist = startHistory(t); } }}>Keep theirs</Button>
      <Button onclick={() => void save(true)}>Write mine over it</Button>
    </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
