<script lang="ts">
  /**
   * The panel editor (docs/plans/specs/v2-panel-designer.md 5.1): catalogue on the left (Signals
   * by family with their live value and type, and Elements), the canvas in the centre on a chosen
   * screen frame, the inspector on the right, the sample data and look under the canvas.
   *
   * - Add: click a signal or an element (first free place), or drag it onto the canvas (pointer
   *   events, never HTML5 drag and drop). A signal becomes the default element of its type.
   * - Arrangements: the default one and one per screen shape; a shape without its own follows the
   *   default ("automatic") until customised; Reset makes it automatic again.
   * - Undo / Redo: 50 steps (Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y outside text fields).
   * - Issues: parsePanel's list on the document as stored, and the touch check on a touch frame;
   *   an issue that would drop an element blocks Save. Save goes through the designer store; a
   *   file changed in another window asks before writing over it.
   * - Buttons press nothing while designing. Unsaved edits are guarded on navigation (app.draft).
   */
  import StageGrip from './StageGrip.svelte';
  import { stage } from '@/lib/designer/stageSize.svelte';
  import type { Sides } from '@/lib/cockpit/grid';
  import { onDestroy, setContext, untrack } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Undo2 from '@lucide/svelte/icons/undo-2';
  import Redo2 from '@lucide/svelte/icons/redo-2';
  import Save from '@lucide/svelte/icons/save';
  import Copy from '@lucide/svelte/icons/copy';
  import Share2 from '@lucide/svelte/icons/share-2';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import CornerLeftUp from '@lucide/svelte/icons/corner-left-up';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import DzTabs from './DzTabs.svelte';
  import PanelCanvas from './PanelCanvas.svelte';
  import ElementInspector from './ElementInspector.svelte';
  import CustomPanel from './CustomPanel.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import LookOptions from './LookOptions.svelte';
  import PanelOverlayDialog from './PanelOverlayDialog.svelte';
  import Cast from '@lucide/svelte/icons/cast';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import {
    KIND_HINT,
    KIND_LABEL,
    PALETTE_GROUPS,
    TEMPLATES,
    addTwoWay,
    newElement,
    setLayer,
    blankPanel,
    type TemplateId,
    addElement,
    arrangementOf,
    canSave,
    changeKind,
    customise,
    defaultKindFor,
    drawLayer,
    duplicateElement,
    editorIssues,
    elementName,
    freshId,
    copyName,
    layerOf,
    moveElement,
    patchElement,
    placeWords,
    removeElement,
    reorderElement,
    resetArrangement,
    resizeElement,
    stretchElement,
    sameJson,
    tileSize,
    type Arrangement,
    type LayerRef,
  } from '@/lib/designer/editor';
  import { TWO_WAY, TWO_WAY_IDS, twoWayHint, type TwoWayId } from '@/lib/designer/twoWay';
  import PanelIcon from './elements/PanelIcon.svelte';
  import { parsePanel, toStored, type Element, type ElementKind, type Panel } from '@/lib/designer/panel';
  import { SHAPES, type InputKind, type Shape } from '@/lib/designer/shapes';
  import { SHAPE_LABEL, SCREEN_FRAMES } from '@/lib/designer/designs';
  import { surfaceScale } from '@/lib/designer/fit';
  import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, type Look } from '@/lib/designer/look';
  import { kindWords, pickableSignals, signalWords } from '@/lib/designer/catalog';
  import { defOf } from '@/lib/designer/pluginValues';
  import { readSignal, readingText } from '@/lib/designer/values';
  import { CONTEXT_LABEL, SAMPLE_CONTEXTS, sampleValues } from '@/lib/designer/viewer';
  import { panelIdsInUse, putPanel } from '@/lib/designer/layouts';
  import { SURFACE_LABEL, surfaceReport } from '@/lib/designer/surfaces';
  import { exportPanel, type ShareFile } from '@/lib/designer/share';
  import { designer, DesignerConflict } from '@/lib/designer/store.svelte';
  import { signals } from '@/lib/stores/signals.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import { withPcHidden } from '@/lib/designer/pcValues';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';
  import type { MockSignalStep } from '@/lib/contract/mock-signals';
  import { cn } from '@/lib/utils';

  let {
    id,
    start,
    readonly = false,
    from = 'built-in',
    onclose,
    onsaved,
    onduplicate,
  }: {
    /** The user panel's id; null for a new one (an id is made on the first save). */
    id: string | null;
    start: Panel;
    /** A built-in or a pack's: look only, Duplicate to edit. */
    readonly?: boolean;
    /** Whose a read-only one is: built-in, or a content pack's. */
    from?: string;
    onclose: () => void;
    onsaved: (id: string) => void;
    onduplicate: (p: Panel) => void;
  } = $props();

  const uid = $props.id();
  // The document as opened (for "unsaved" and for a stale save's check); the editor's history.
  let origin = $state.raw<Panel>(untrack(() => start));
  let hist = $state.raw<History<Panel>>(startHistory(untrack(() => start)));
  const panel = $derived(hist.now);
  let savedId = $state<string | null>(untrack(() => id));

  let arr = $state<Arrangement>('default');
  let stack = $state<LayerRef['stack'] | null>(null);
  let selected = $state<number | null>(null);
  let catTab = $state<'signals' | 'elements'>('signals');
  let query = $state('');
  let frameId = $state('monitor');
  let input = $state<InputKind>('pointer');
  let lookId = $state<string>('clean');
  let data = $state<'sample' | 'live'>('sample');
  let context = $state<MockSignalStep>('ship');
  let everyLook = $state(false);
  let say = $state('');
  let share = $state<ShareFile | null>(null);
  let overlayOpen = $state(false);
  let conflict = $state(false);
  let saving = $state(false);
  let canvas = $state<PanelCanvas | null>(null);

  // The canvas fits the window's height: the editor stays usable at 1280x720.
  let winH = $state(typeof window === 'undefined' ? 800 : window.innerHeight);
  const stageMax = $derived(stage.h ?? Math.max(240, Math.min(760, Math.round(winH * (stage.wide ? 0.6 : 0.5)))));
  const ref = $derived<LayerRef>(stack ? { arr, stack } : { arr });
  const automatic = $derived(arr !== 'default' && !panel.shapes?.[arr]);
  const layer = $derived(layerOf(panel, automatic ? { arr: 'default' } : ref) ?? { elements: [], within: [0, 0, 24, 24] as [number, number, number, number] });
  const sel = $derived(selected !== null ? (layer.elements[selected] ?? null) : null);
  const draw = $derived(drawLayer(panel, automatic ? { arr: 'default' } : ref));
  const frames = [...SCREEN_FRAMES, { id: 'overlay', label: 'Stream overlay 1920x1080', w: 1920, h: 1080 }];
  const frame = $derived(frames.find((f) => f.id === frameId) ?? frames[0]!);
  const tile = $derived(tileSize(frame, panel.size.default, arr));
  const looks = $derived<{ id: string; look: Look; own: boolean }[]>([
    ...BUILTIN_LOOK_IDS.map((k) => ({ id: k, look: BUILTIN_LOOKS[k], own: false })),
    ...Object.entries(designer.data.looks).map(([k, l]) => ({ id: k, look: l, own: true })),
    ...designer.packItems.flatMap((it) => (it.look && !Object.hasOwn(designer.data.looks, it.ref) ? [{ id: it.ref, look: it.look.look, own: false }] : [])),
  ]);
  const look = $derived(looks.find((l) => l.id === lookId)?.look ?? BUILTIN_LOOKS.hud);
  // The wheel menu's fields draw it to try, in this look.
  setContext('dz-look', () => look);
  const dirty = $derived(!readonly && (savedId === null ? canUndo(hist) : !sameJson(panel, origin)));
  const DRAFT = 'This panel';

  // ---- Values: sample data moving slowly, or the live store --------------------------------
  let t = $state(30);
  let reduced = $state(false);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const m = matchMedia('(prefers-reduced-motion: reduce)');
    reduced = m.matches;
    const on = () => (reduced = m.matches);
    m.addEventListener('change', on);
    return () => m.removeEventListener('change', on);
  });
  $effect(() => {
    if (data !== 'sample' || reduced) return;
    const h = setInterval(() => (t += 1), 1000);
    return () => clearInterval(h);
  });
  $effect(() => {
    if (data !== 'live') return;
    return signals.hold();
  });
  const sample = $derived(data === 'sample' ? sampleValues(context, t) : undefined);
  /** The main window's "Place and destination" switch covers the inspector's live reading (the previews: CustomPanel.svelte). */
  const places = viewPlaces('main');
  const values = $derived(data === 'sample' ? (sample ?? null) : places.on ? signals.latest : withPcHidden(signals.latest));

  // ---- Issues ---------------------------------------------------------------------------------
  const issues = $derived(editorIssues(panel, { touchTile: input === 'touch' ? tile : null }));
  const blocking = $derived(new Set(issues.filter((r) => r.blocking && r.target && r.target.arr === (automatic ? 'default' : arr) && !stack).map((r) => r.target!.index)));
  const saveOk = $derived(canSave(issues));
  const surfaces = $derived(surfaceReport(panel));

  // ---- History --------------------------------------------------------------------------------
  function commit(next: Panel | null, key: string | null = null, words = ''): boolean {
    if (!next) {
      say = words || 'No room there: it would overlap another element.';
      return false;
    }
    hist = record(hist, next, key);
    if (words) say = words;
    return true;
  }
  function doUndo() {
    if (!canUndo(hist)) return;
    hist = undo(hist);
    selected = null;
    say = 'Undone.';
  }
  function doRedo() {
    if (!canRedo(hist)) return;
    hist = redo(hist);
    selected = null;
    say = 'Redone.';
  }
  function onKey(e: KeyboardEvent) {
    const tgt = e.target as HTMLElement | null;
    if (tgt?.closest('input, textarea, select, [contenteditable=true]')) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === 'z' && !e.shiftKey) {
      e.preventDefault();
      doUndo();
    } else if ((k === 'z' && e.shiftKey) || k === 'y') {
      e.preventDefault();
      doRedo();
    }
  }

  // ---- Edits ------------------------------------------------------------------------------------
  const rel = (x: number, y: number) => ({ x: x - layer.within[0], y: y - layer.within[1] });

  function add(kind: ElementKind, signal?: string, at?: { x: number; y: number }) {
    if (readonly || automatic) {
      say = readonly ? 'Read-only: Duplicate it to edit.' : `Customise ${SHAPE_LABEL[arr as Shape]} first.`;
      return;
    }
    const r = addElement(panel, ref, kind, { signal, ...(at ? rel(at.x, at.y) : {}) });
    if (!r.ok) {
      say = r.reason === 'too_many' ? 'A panel holds 48 elements at most.' : 'No free room on the panel.';
      return;
    }
    commit(r.panel);
    selected = r.index;
    const el = layerOf(r.panel, ref)!.elements[r.index]!;
    say = `Added ${elementName(el)} at ${placeWords(el.at)}.`;
  }
  /** A working control to change: the element its template describes, at the first free place. */
  function addTemplate(id: TemplateId) {
    const t = TEMPLATES[id].element;
    if (readonly || automatic) return;
    const r = addElement(panel, ref, t.kind);
    if (!r.ok) {
      say = r.reason === 'too_many' ? 'A panel holds 48 elements at most.' : 'No free room on the panel.';
      return;
    }
    const layer = layerOf(r.panel, ref)!;
    commit(setLayer(r.panel, ref, layer.elements.map((e, i) => (i === r.index ? (structuredClone({ ...t, at: e.at }) as unknown as typeof e) : e))));
    selected = r.index;
    say = `Added ${TEMPLATES[id].label}. Change its words, action and rules in the inspector.`;
  }
  /** One key for a switch, by the switch's name: its states, words, icons and both actions are filled in. */
  function addSwitch(id: TwoWayId) {
    if (readonly || automatic) return;
    const r = addTwoWay(panel, ref, id);
    if (!r.ok) {
      say = r.reason === 'too_many' ? 'A panel holds 48 elements at most.' : 'No free room on the panel.';
      return;
    }
    commit(r.panel);
    selected = r.index;
    say = `Added the two-way button ${TWO_WAY[id].label}.`;
  }
  /** Kinds that need a square to look like themselves. */
  const ROUND: readonly ElementKind[] = ['gauge', 'compass', 'levels', 'dial', 'shield', 'ship'];
  const SAMPLE_SIGNAL: Partial<Record<ElementKind, string>> = { readout: 'ship.speed', bar: 'ship.hull', gauge: 'ship.fuel.hydrogen', tape: 'ship.heading', compass: 'ship.heading', lamp: 'control.lights', shield: 'ship.shield.faces', spark: 'ship.speed', timer: 'mission.tracked.ends_at', list: 'alert.fired' };
  /** One element of a kind with sample values, for the palette; none for the kinds with nothing to draw. */
  function drawnSample(k: ElementKind): Panel | null {
    if (k === 'stack' || k === 'frame' || k === 'text' || k === 'list') return null;
    const el = k === 'button' ? { ...TEMPLATES.three.element, at: [0, 0, 24, 24] } : k === 'lamps' ? { kind: 'lamps', at: [0, 0, 24, 24], columns: 3, items: [{ signal: 'control.lights', label: 'Lights' }, { signal: 'control.gear', label: 'Gear' }, { signal: 'control.power.shields', label: 'Shields' }] } : k === 'levels' ? { kind: 'levels', at: [0, 0, 24, 24], style: 'columns', items: [{ signal: 'ship.hull', label: 'Hull' }, { signal: 'ship.fuel.quantum', label: 'Fuel' }, { signal: 'ship.boost', label: 'Boost' }] } : k === 'progress' ? { kind: 'progress', at: [0, 0, 24, 24], signal: 'mission.tracked.objectives_done', goal_signal: 'mission.tracked.objectives_total', label: 'Objectives', style: 'bar' } : newElement(k, [0, 0, 24, 24], SAMPLE_SIGNAL[k]);
    return { ...blankPanel(KIND_LABEL[k]), elements: [el as Element] };
  }
  function addSignal(sid: string) {
    const d = defOf(sid);
    if (d) add(defaultKindFor(d), sid);
  }
  function move(i: number, x: number, y: number): boolean {
    if (readonly || automatic) return false;
    const p = rel(x, y);
    const next = moveElement(panel, ref, i, p.x, p.y);
    const ok = commit(next, `move-${i}`);
    if (ok) say = `${elementName(layer.elements[i]!)}: ${placeWords(layerOf(next!, ref)!.elements[i]!.at)}.`;
    return ok;
  }
  function size(i: number, sides: Sides, dx: number, dy: number): boolean {
    if (readonly || automatic) return false;
    const next = stretchElement(panel, ref, i, sides, dx, dy);
    const ok = commit(next, `size-${i}`, next ? '' : 'No room: its neighbours have no more to give, or it would cut off what is inside it.');
    if (ok) say = `${elementName(layer.elements[i]!)}: ${placeWords(layerOf(next!, ref)!.elements[i]!.at)}.`;
    return ok;
  }
  function place(x: number, y: number, w: number, h: number) {
    if (selected === null) return;
    const i = selected;
    const sized = resizeElement(panel, ref, i, w, h) ?? panel;
    const moved = moveElement(sized, ref, i, x - layer.within[0], y - layer.within[1]);
    commit(moved, null, moved ? '' : 'No room there: it would overlap another element.');
  }
  function remove(i: number) {
    if (readonly || automatic) return;
    const el = layer.elements[i];
    if (!el) return;
    commit(removeElement(panel, ref, i), null, `Removed ${elementName(el)}. Undo brings it back.`);
    selected = null;
  }
  function dup(i: number) {
    const r = duplicateElement(panel, ref, i);
    if (!r.ok) {
      say = r.reason === 'too_many' ? 'A panel holds 48 elements at most.' : 'No free room for a copy.';
      return;
    }
    commit(r.panel, null, 'Copied.');
    selected = r.index;
  }
  function reorder(i: number, d: number) {
    const r = reorderElement(panel, ref, i, d);
    commit(r.panel);
    selected = r.index;
  }
  function patch(p: Record<string, unknown>, key?: string) {
    if (selected === null || readonly) return;
    commit(patchElement(panel, ref, selected, p), key ?? null);
  }
  function patchPanel(p: Partial<Panel>, key?: string) {
    if (readonly) return;
    const next: Panel = { ...panel, ...p };
    for (const k of Object.keys(p) as (keyof Panel)[]) if (p[k] === undefined) delete next[k];
    commit(next, key ?? null);
  }
  function pickArr(a: Arrangement) {
    arr = a;
    stack = null;
    selected = null;
  }
  function enter(branch: number | 'else') {
    if (selected === null) return;
    stack = { index: selected, branch };
    selected = null;
    say = `Editing ${branch === 'else' ? '"otherwise"' : `case ${branch + 1}`} of the switch. Its elements stay inside it.`;
  }

  // ---- Catalogue drag (pointer events) --------------------------------------------------------
  let carry = $state<{ label: string; x: number; y: number } | null>(null);
  let pending: { sx: number; sy: number; go: (at?: { x: number; y: number }) => void; label: string; id: number; touch: boolean } | null = null;
  let dragged = false;

  function grab(e: PointerEvent, label: string, go: (at?: { x: number; y: number }) => void) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    pending = { sx: e.clientX, sy: e.clientY, go, label, id: e.pointerId, touch: e.pointerType === 'touch' };
    dragged = false;
    window.addEventListener('pointermove', carryMove);
    window.addEventListener('pointerup', carryUp);
    window.addEventListener('pointercancel', carryEnd);
  }
  function carryMove(e: PointerEvent) {
    if (!pending || e.pointerId !== pending.id) return;
    if (!carry && Math.hypot(e.clientX - pending.sx, e.clientY - pending.sy) < 6) return;
    // On touch the list scrolls up and down (touch-action: pan-y); a sideways drag carries.
    if (!carry && pending.touch && Math.abs(e.clientX - pending.sx) < Math.abs(e.clientY - pending.sy)) return carryEnd();
    carry = { label: pending.label, x: e.clientX, y: e.clientY };
  }
  function carryUp(e: PointerEvent) {
    const p = pending;
    if (!p || e.pointerId !== p.id) return;
    if (carry) {
      dragged = true;
      const at = canvas?.cellAt(e.clientX, e.clientY) ?? null;
      if (at) p.go(at);
      else say = 'Dropped outside the canvas: nothing added.';
    }
    carryEnd();
  }
  function carryEnd() {
    pending = null;
    carry = null;
    window.removeEventListener('pointermove', carryMove);
    window.removeEventListener('pointerup', carryUp);
    window.removeEventListener('pointercancel', carryEnd);
  }
  /** A click that ended a drag adds nothing more. */
  function clickAdd(go: () => void) {
    if (dragged) {
      dragged = false;
      return;
    }
    go();
  }
  onDestroy(carryEnd);

  const groups = $derived(pickableSignals(() => true, query, true));

  // ---- Save -------------------------------------------------------------------------------------
  async function save(force = false) {
    if (readonly || !saveOk) return;
    const r = parsePanel(JSON.parse(JSON.stringify(toStored(panel))), { source: 'stored' });
    if (!r.ok) {
      toast('error', 'Not saved', r.error);
      return;
    }
    const before = origin;
    const target = savedId ?? freshId('panel', panelIdsInUse(designer.data));
    saving = true;
    try {
      await designer.change(
        (l) => putPanel(l, target, r.panel),
        (fresh) => (savedId === null ? !fresh.panels[target] : sameJson(fresh.panels[target]?.panel, before)),
        force,
      );
      origin = r.panel;
      hist = { ...seal(hist), now: r.panel };
      savedId = target;
      conflict = false;
      toast('success', `Saved ${r.panel.name}`);
      onsaved(target);
    } catch (e) {
      if (e instanceof DesignerConflict) conflict = true;
      else toast('error', 'Not saved', toContractError(e).message);
    } finally {
      saving = false;
    }
  }
  function keepTheirs() {
    conflict = false;
    const theirs = savedId ? designer.data.panels[savedId]?.panel : null;
    if (theirs) {
      origin = theirs;
      hist = startHistory(theirs);
    }
    say = 'Their version is shown; your changes were dropped.';
  }

  // Unsaved edits: navigation asks first.
  $effect(() => {
    if (!dirty) {
      if (app.draft?.label === DRAFT) app.draft = null;
      return;
    }
    app.draft = {
      label: DRAFT,
      save: async () => {
        await save();
        return !dirty;
      },
      discard: () => {
        hist = startHistory(origin);
      },
    };
  });
  onDestroy(() => {
    if (app.draft?.label === DRAFT) app.draft = null;
  });

  function close() {
    if (dirty) {
      app.pending = { kind: 'leave', what: 'close the panel editor', proceed: onclose };
      app.draft = { label: DRAFT, save: async () => (await save(), !dirty), discard: () => (hist = startHistory(origin)) };
      return;
    }
    onclose();
  }
</script>

<svelte:window onkeydown={onKey} bind:innerHeight={winH} />

<div class="dz grid gap-3">
  <!-- Top bar: back, name, history, save -->
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="ghost" size="sm" onclick={close}><ArrowLeft aria-hidden="true" /> Panels</Button>
    <h2 class="min-w-[10rem] flex-1 truncate text-[16px] font-semibold">{panel.name}{#if readonly}<span class="text-muted-foreground ml-2 text-[12px] font-normal">{from}, read-only</span>{:else if dirty}<span class="text-warning ml-2 text-[12px] font-normal">unsaved</span>{/if}</h2>
    {#if !readonly}
      <Button variant="ghost" size="sm" disabled={!canUndo(hist)} onclick={doUndo} aria-keyshortcuts="Control+Z"><Undo2 aria-hidden="true" /> Undo</Button>
      <Button variant="ghost" size="sm" disabled={!canRedo(hist)} onclick={doRedo} aria-keyshortcuts="Control+Shift+Z"><Redo2 aria-hidden="true" /> Redo</Button>
    {/if}
    <Button variant="outline" size="sm" onclick={() => onduplicate({ ...panel, name: copyName(panel.name, Object.values(designer.data.panels).map((p) => p.panel.name)) })}><Copy aria-hidden="true" /> Duplicate</Button>
    <Button variant="outline" size="sm" onclick={() => (share = exportPanel(panel, app.overview?.app_version ?? ''))}><Share2 aria-hidden="true" /> Share</Button>
    <Button variant="outline" size="sm" disabled={!readonly && (savedId === null || dirty)} title={!readonly && (savedId === null || dirty) ? 'Save first' : undefined} onclick={() => (overlayOpen = true)}><Cast aria-hidden="true" /> Use as overlay</Button>
    {#if !readonly}
      <Button variant="ghost" size="sm" disabled={!dirty || savedId === null} onclick={() => (hist = record(hist, origin))}>Cancel changes</Button>
      <Button size="sm" disabled={!saveOk || saving || (!dirty && savedId !== null)} aria-describedby="{uid}-savewhy" onclick={() => void save()}><Save aria-hidden="true" /> Save</Button>
    {/if}
  </div>
  {#if !readonly && !saveOk}<p id="{uid}-savewhy" class="text-destructive text-[12px]">Save waits for the issues marked below: each would drop an element.</p>{/if}

  <div class="dz-shell" data-wide={stage.wide || undefined}>
    <!-- Left: catalogue -->
    <aside class="dz-cat dz-box" aria-label="Catalogue">
      <div class="px-2 pt-1">
        <DzTabs size="sm" idBase="{uid}-cat" label="Catalogue" value={catTab} onselect={(v) => (catTab = v)} tabs={[{ id: 'signals', label: 'Signals' }, { id: 'elements', label: 'Elements' }]} />
      </div>
      <div id="{uid}-cat-panel" role="tabpanel" aria-labelledby="{uid}-cat-tab-{catTab}" class="grid grid-cols-[minmax(0,1fr)] gap-2 p-2">
        {#if catTab === 'signals'}
          <label for="{uid}-q" class="sr-only">Search signals</label>
          <Input id="{uid}-q" type="search" placeholder="Search signals" bind:value={query} autocomplete="off" />
          <p class="text-muted-foreground text-[11.5px]">Click to add, or drag onto the canvas.</p>
          {#each groups as g (g.family)}
            <section aria-label={g.label}>
              <h3 class="text-muted-foreground mb-1 text-[10.5px] font-semibold tracking-wide uppercase">{g.label}</h3>
              <ul class="grid grid-cols-[minmax(0,1fr)] gap-0.5">
                {#each g.signals as d (d.id)}
                  <li>
                    <button
                      type="button"
                      class="hover:bg-accent/50 focus-visible:ring-ring/60 flex w-full touch-pan-y items-center gap-2 rounded-md px-1.5 py-1 text-left outline-none select-none focus-visible:ring-2 disabled:opacity-50"
                      disabled={readonly || automatic}
                      aria-label="Add {signalWords(d.id)} ({kindWords(d)})"
                      onpointerdown={(e) => grab(e, signalWords(d.id), (at) => add(defaultKindFor(d), d.id, at))}
                      onclick={() => clickAdd(() => addSignal(d.id))}
                    >
                      <span class="min-w-0 flex-1">
                        <span class="block truncate text-[12.5px]">{signalWords(d.id)}</span>
                        <span class="text-muted-foreground block truncate text-[10.5px]">{kindWords(d)}</span>
                      </span>
                      <span class="mono text-muted-foreground shrink-0 text-[11px]">{readingText(readSignal(values, d.id), d)}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            </section>
          {/each}
        {:else}
          <p class="text-muted-foreground text-[11.5px]">Added unbound: pick its signal in the inspector.</p>
          <ul class="grid gap-1">
            {#each PALETTE_GROUPS as pg (pg.label)}
              <li class="text-muted-foreground pt-1.5 text-[11.5px] font-semibold">{pg.label}</li>
              {#if pg.label === 'Controls'}
                <li class="border-primary/50 rounded-md border px-2 py-1.5" data-two-way>
                  <span class="block text-[12.5px] font-medium">Two-way button</span>
                  <span class="text-muted-foreground block text-[11px]">One key that shows the state now; a press does the opposite. Pick the switch:</span>
                  <span class="mt-1.5 grid grid-cols-2 gap-1">
                    {#each TWO_WAY_IDS as id (id)}
                      {@const pair = 'sent' in TWO_WAY[id]}
                      <button
                        type="button"
                        class="hover:bg-accent/50 focus-visible:ring-ring/60 flex min-h-8 min-w-0 items-center gap-1.5 rounded-md border px-1.5 py-1 text-left text-[12px] outline-none focus-visible:ring-2 disabled:opacity-50"
                        disabled={readonly || automatic || (pair && !!stack)}
                        title={pair && stack ? 'Not inside a stack: add it beside the stack' : twoWayHint(id)}
                        aria-label="Add the two-way button {TWO_WAY[id].label}: {twoWayHint(id)}"
                        onclick={() => addSwitch(id)}
                      >
                        <PanelIcon name={TWO_WAY[id].icon} class="size-3.5 shrink-0" /><span class="min-w-0 leading-tight">{TWO_WAY[id].label}</span>{#if pair}<span class="text-muted-foreground ml-auto shrink-0" aria-hidden="true">*</span>{/if}
                      </button>
                    {/each}
                  </span>
                  <span class="text-muted-foreground mt-1.5 block text-[11px]">* The game does not report these reliably: the key shows what StarOrg Codex last sent, and both choices until then.</span>
                </li>
                {#each Object.entries(TEMPLATES) as [id, t] (id)}
                  <li>
                    <button
                      type="button"
                      class="hover:bg-accent/50 focus-visible:ring-ring/60 border-primary/50 w-full rounded-md border px-2 py-1.5 text-left outline-none focus-visible:ring-2 disabled:opacity-50"
                      disabled={readonly || automatic}
                      onclick={() => addTemplate(id as TemplateId)}
                    >
                      <span class="block text-[12.5px] font-medium">Start from: {t.label}</span>
                      <span class="text-muted-foreground block text-[11px]">{t.hint}</span>
                    </button>
                  </li>
                {/each}
              {/if}
            {#each pg.kinds as k (k)}
              {#if !(k === 'stack' && stack)}
                <li>
                  <button
                    type="button"
                    class="hover:bg-accent/50 focus-visible:ring-ring/60 w-full touch-pan-y rounded-md border px-2 py-1.5 text-left outline-none select-none focus-visible:ring-2 disabled:opacity-50"
                    disabled={readonly || automatic}
                    onpointerdown={(e) => grab(e, KIND_LABEL[k], (at) => add(k, undefined, at))}
                    onclick={() => clickAdd(() => add(k))}
                  >
                    <span class="block text-[12.5px] font-medium">{KIND_LABEL[k]}</span>
                    <span class="text-muted-foreground block text-[11px]">{KIND_HINT[k]}</span>
                    {#if drawnSample(k)}<span class="dz-kind pointer-events-none mt-1 block" style:height="{ROUND.includes(k) ? 132 : 76}px" inert aria-hidden="true"><CustomPanel panel={drawnSample(k)!} {look} {sample} input="pointer" preview /></span>{/if}
                  </button>
                </li>
              {/if}
            {/each}
            {/each}
          </ul>
        {/if}
      </div>
    </aside>

    <!-- Centre: canvas, arrangement, foot bar, list, issues, previews -->
    <section class="dz-main grid gap-3" aria-label="Canvas">
      <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Arrangement">
        {#each ['default', ...SHAPES] as const as a (a)}
          <button
            type="button"
            role="radio"
            aria-checked={arr === a}
            class={cn('focus-visible:ring-ring/60 rounded-md border px-2.5 py-1 text-[12px] outline-none focus-visible:ring-2', arr === a ? 'border-primary bg-primary/10 font-semibold' : 'hover:bg-accent/50')}
            onclick={() => pickArr(a)}
          >
            {a === 'default' ? 'Default' : SHAPE_LABEL[a]}
            {#if a !== 'default'}<span class="text-muted-foreground ml-1 text-[10.5px]">{panel.shapes?.[a] ? 'customised' : 'automatic'}</span>{/if}
          </button>
        {/each}
      </div>
      {#if arr !== 'default'}
        <div class="bg-muted/50 flex flex-wrap items-center gap-2 rounded-md px-3 py-2 text-[12.5px]">
          {#if automatic}
            <span class="min-w-0 flex-1">Automatic: a {SHAPE_LABEL[arr].toLowerCase()} tile draws the default arrangement, scaled.</span>
            {#if !readonly}<Button size="sm" variant="outline" onclick={() => commit(customise(panel, arr as Shape), null, `${SHAPE_LABEL[arr as Shape]} customised: edit it on its own.`)}>Customise for {SHAPE_LABEL[arr].split(' ')[0]}</Button>{/if}
          {:else}
            <span class="min-w-0 flex-1">Customised: a {SHAPE_LABEL[arr].toLowerCase()} tile draws this arrangement.</span>
            {#if !readonly}<Button size="sm" variant="outline" onclick={() => commit(resetArrangement(panel, arr as Shape), null, 'Back to automatic.')}><RotateCcw aria-hidden="true" /> Reset to automatic</Button>{/if}
          {/if}
        </div>
      {/if}
      {#if stack}
        <div class="bg-primary/10 flex flex-wrap items-center gap-2 rounded-md px-3 py-2 text-[12.5px]">
          <span class="min-w-0 flex-1">Inside the switch: {stack.branch === 'else' ? '"otherwise"' : `case ${stack.branch + 1}`}. Elements stay within its outline.</span>
          <Button size="sm" variant="outline" onclick={() => ((selected = stack!.index), (stack = null))}><CornerLeftUp aria-hidden="true" /> Back to the panel</Button>
        </div>
      {/if}

      <PanelCanvas
        bind:this={canvas}
        {draw}
        {look}
        sample={data === 'sample' ? sample : undefined}
        {input}
        {tile}
        elements={layer.elements}
        within={layer.within}
        {selected}
        issues={blocking}
        frame={frameId === 'overlay' ? 'overlay' : 'screen'}
        maxHeight={stageMax}
        textScale={frameId === 'overlay' ? 1 : surfaceScale(frame.w, frame.h)}
        onselect={(i) => (selected = i)}
        onmove={move}
        onresize={size}
        onremove={remove}
      />
      <StageGrip height={stageMax} />
      <p class="sr-only" aria-live="polite">{say}</p>
      <p class="text-muted-foreground min-h-[1.2em] text-[12px]" aria-hidden="true">{say}</p>

      <!-- Foot: what drives the drawing -->
      <div class="dz-box flex flex-wrap items-end gap-3 p-2.5">
        <div class="grid gap-1">
          <span class="text-[11.5px] font-medium" id="{uid}-data-l">Data</span>
          <Segmented ariaLabel="Data" size="sm" bind:value={data} options={[{ id: 'sample', label: 'Sample' }, { id: 'live', label: 'Live' }]} />
        </div>
        {#if data === 'sample'}
          <div class="grid gap-1">
            <label for="{uid}-ctx" class="text-[11.5px] font-medium">Doing</label>
            <select id="{uid}-ctx" class="border-input bg-background h-8 rounded-md border px-2 text-[12.5px]" bind:value={context}>
              {#each SAMPLE_CONTEXTS as c (c)}<option value={c}>{CONTEXT_LABEL[c]}</option>{/each}
            </select>
          </div>
        {/if}
        <div class="grid gap-1">
          <label for="{uid}-look" class="text-[11.5px] font-medium">Look</label>
          <select id="{uid}-look" class="border-input bg-background h-8 rounded-md border px-2 text-[12.5px]" bind:value={lookId}>
            <LookOptions current={lookId} />
          </select>
        </div>
        <div class="grid gap-1">
          <label for="{uid}-frame" class="text-[11.5px] font-medium">Screen</label>
          <select id="{uid}-frame" class="border-input bg-background h-8 rounded-md border px-2 text-[12.5px]" bind:value={frameId}>
            {#each frames as f (f.id)}<option value={f.id}>{f.label}</option>{/each}
          </select>
        </div>
        <div class="grid gap-1">
          <span class="text-[11.5px] font-medium">Input</span>
          <Segmented ariaLabel="Input of the screen" size="sm" bind:value={input} options={[{ id: 'touch', label: 'Touch' }, { id: 'pointer', label: 'Pointer' }, { id: 'view', label: 'View' }]} />
        </div>
        <span class="text-muted-foreground mono text-[11px]">tile {tile.w}x{tile.h} px</span>
      </div>

      <!-- Elements list: does everything without dragging -->
      <section class="dz-box p-2.5" aria-labelledby="{uid}-list-h">
        <h3 id="{uid}-list-h" class="mb-1.5 text-[13px] font-semibold">Elements {automatic ? '(default arrangement, read-only here)' : ''}</h3>
        {#if !layer.elements.length}
          <p class="text-muted-foreground text-[12.5px]">None yet. Pick a signal or an element on the left.</p>
        {:else}
          <ol class="grid gap-1">
            {#each layer.elements as el, i (i)}
              <li class={cn('flex items-center gap-1.5 rounded-md border px-1.5 py-1', selected === i && 'border-primary bg-primary/5')}>
                <button type="button" class="focus-visible:ring-ring/60 min-w-0 flex-1 truncate rounded px-1 text-left text-[12.5px] outline-none focus-visible:ring-2" aria-pressed={selected === i} onclick={() => (selected = i)}>
                  {#if blocking.has(i)}<CircleAlert class="text-destructive mr-1 inline size-3.5" aria-label="Has an issue" />{/if}{elementName(el)}
                  <span class="text-muted-foreground mono ml-1 text-[10.5px]">{el.at.join(',')}</span>
                </button>
                {#if !readonly && !automatic}
                  <Button size="icon-sm" variant="ghost" aria-label="Move {elementName(el)} up the list" disabled={i === 0} onclick={() => reorder(i, -1)}><ChevronUp aria-hidden="true" /></Button>
                  <Button size="icon-sm" variant="ghost" aria-label="Move {elementName(el)} down the list" disabled={i === layer.elements.length - 1} onclick={() => reorder(i, 1)}><ChevronDown aria-hidden="true" /></Button>
                {/if}
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <!-- Issues -->
      <section class="dz-box p-2.5" aria-labelledby="{uid}-iss-h">
        <h3 id="{uid}-iss-h" class="mb-1.5 text-[13px] font-semibold">Issues {#if issues.length}<span class="text-muted-foreground font-normal">({issues.length})</span>{/if}</h3>
        {#if !issues.length}
          <p class="text-success text-[12.5px]">None: the panel saves as you see it.</p>
        {:else}
          <ul class="grid gap-1">
            {#each issues as r, i (i)}
              <li class="flex items-start gap-1.5 text-[12.5px]">
                {#if r.blocking}<CircleAlert class="text-destructive mt-0.5 size-3.5 shrink-0" aria-label="Blocks Save" />{:else}<TriangleAlert class="text-warning mt-0.5 size-3.5 shrink-0" aria-label="Note" />{/if}
                {#if r.target && r.target.arr === (automatic ? 'default' : arr) && !stack}
                  <button type="button" class="text-left underline-offset-2 hover:underline focus-visible:underline" onclick={() => (selected = r.target!.index)}>{r.text}</button>
                {:else}
                  <span>{r.text}{r.target && r.target.arr !== arr ? ` (in ${r.target.arr === 'default' ? 'the default arrangement' : SHAPE_LABEL[r.target.arr]})` : ''}</span>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <!-- Where it can show, and what each surface drops -->
      <section class="dz-box p-2.5" aria-labelledby="{uid}-surf-h">
        <h3 id="{uid}-surf-h" class="mb-1.5 text-[13px] font-semibold">Where it shows</h3>
        <ul class="grid gap-1.5">
          {#each surfaces as s (s.surface)}
            <li class="text-[12.5px]">
              <span class="font-medium">{SURFACE_LABEL[s.surface]}:</span>
              <span class={s.shown ? (s.reasons.length ? 'text-warning' : 'text-success') : 'text-muted-foreground'}>{s.shown ? (s.reasons.length ? 'shows, with notes' : 'shows') : 'not shown'}</span>
              {#if s.reasons.length}<ul class="text-muted-foreground ml-4 list-disc text-[12px]">{#each s.reasons as r (r)}<li>{r}</li>{/each}</ul>{/if}
            </li>
          {/each}
        </ul>
      </section>

      <!-- Preview as it will show -->
      <section class="dz-box grid gap-2 p-2.5" aria-labelledby="{uid}-pv-h">
        <div class="flex flex-wrap items-center gap-2">
          <h3 id="{uid}-pv-h" class="flex-1 text-[13px] font-semibold">Preview{everyLook ? ': every look' : `: ${look.name}`}</h3>
          <label class="flex items-center gap-2 text-[12.5px]"><input type="checkbox" class="size-4" bind:checked={everyLook} /> In every look</label>
        </div>
        <div class="flex flex-wrap gap-3" inert>
          {#each everyLook ? looks : [{ id: lookId, look, own: false }] as l (l.id)}
            <figure class="grid gap-1">
              <div style:width="{Math.min(360, tile.w)}px" style:height="{(Math.min(360, tile.w) / tile.w) * tile.h}px"><CustomPanel {panel} look={l.look} sample={data === 'sample' ? sample : undefined} {input} preview /></div>
              {#if everyLook}<figcaption class="text-muted-foreground text-[11px]">{l.look.name}</figcaption>{/if}
            </figure>
          {/each}
        </div>
      </section>
    </section>

    <!-- Right: inspector -->
    <aside class="dz-insp dz-box" aria-label="Inspector">
      <ElementInspector
        {panel}
        layer={ref}
        el={automatic ? null : sel}
        index={automatic ? null : selected}
        {values}
        readonly={readonly || automatic}
        onpatch={patch}
        onpanel={patchPanel}
        onkind={(k) => selected !== null && commit(changeKind(panel, ref, selected, k))}
        onplace={place}
        onenter={enter}
        onremove={() => selected !== null && remove(selected)}
        onduplicate={() => selected !== null && dup(selected)}
      />
    </aside>
  </div>
</div>

{#if carry}<div class="dz-carry" style:left="{carry.x}px" style:top="{carry.y}px" aria-hidden="true">{carry.label}</div>{/if}

<ShareDialog bind:file={share} what="this panel" />
<PanelOverlayDialog bind:open={overlayOpen} panelId={readonly ? null : savedId} from={readonly ? from : null} panel={readonly ? panel : origin} />

<Dialog.Root bind:open={conflict}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Changed in another window</Dialog.Title>
      <Dialog.Description>This panel was saved in another window since you opened it. Write yours over it, or keep theirs and drop your changes.</Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={keepTheirs}>Keep theirs</Button>
      <Button onclick={() => void save(true)}>Write mine over it</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
