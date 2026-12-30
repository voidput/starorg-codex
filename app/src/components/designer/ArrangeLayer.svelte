<script lang="ts">
  /**
   * Build on screen (docs/plans/specs/game-overlay.md; it was Arrange on screen): the overlay built
   * in place, over the game, in the game overlay's own window. Its parts are moved and sized on the
   * overlay editor's canvas, added from a drawer of the editor's parts list, and set in a small
   * inspector; one history undoes all of it. Made-up values and teammates only. It saves nothing:
   * the design goes to the app, which saves it and then ends this. Pages, looks and rules beyond the
   * page logic's contexts stay in the editor: Open in editor gets there.
   *
   * It says "still here" once a second. Without that the app takes the mouse away from this window
   * by itself, so a page that hangs never keeps the game from its clicks. Esc closes what is open
   * (the search's words, the inspector, the drawer), then ends it.
   *
   * The drawer offers only the parts that can work now (lib/designer/partConditions.ts): the kit says
   * what was met at the start, and two of the app's events keep it up to date here: the Plugins list,
   * and whether the player is in a room (that event's connection, nothing of the teammates).
   */
  import { onMount, tick, untrack } from 'svelte';
  import ArrangeBar from './ArrangeBar.svelte';
  import ArrangeDrawer from './ArrangeDrawer.svelte';
  import ArrangeInspector from './ArrangeInspector.svelte';
  import OverlayCanvas from './OverlayCanvas.svelte';
  import { getTransport } from '@/lib/contract/client';
  import { gameOverlayApi } from '@/lib/contract/gameOverlay';
  import { cockpitZones } from '@/lib/designer/cockpitZones';
  import { sameJson } from '@/lib/designer/editor';
  import { inspectorStart } from '@/lib/designer/arrangeFloat';
  import type { ArrangeRefused } from '@/lib/designer/gameOverlayPage';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import { ARRANGE_TEAM, readStart } from '@/lib/designer/overlayArrange';
  import { partName, patchPart, type Effect, type OverlayDesign, type OverlayPart, type PartRect, type PartyOpts } from '@/lib/designer/overlayDesigns';
  import { addOffer, copyPart, placePart, sizePart, stepPart, takeOffPart, type PartEdit, type PartOffer } from '@/lib/designer/overlayEdit';
  import { overlaySample } from '@/lib/designer/overlayUse';
  import { ALL_MET, factsFromPlugins, factsFromRelay, gate, metFrom, type NeedFacts } from '@/lib/designer/partConditions';
  import type { Rule } from '@/lib/designer/rules';
  import { PREVIEW_T, THEME_MAKER, panelFor } from '@/lib/designer/viewer';
  import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS } from '@/lib/designer/look';

  let { start, idle, refused }: { start: unknown; idle: number | null; refused: ArrangeRefused | null } = $props();

  const BEAT_MS = 1000;
  const a = untrack(() => readStart(start));
  const SAMPLE = overlaySample('ship', PREVIEW_T);
  let hist = $state.raw<History<OverlayDesign> | null>(a && (a.draft ? record(startHistory(a.start), a.draft) : startHistory(a.start)));
  let page = $state(a?.page ?? 0);
  let selected = $state<string | null>(null);
  let say = $state(a?.draft ? 'What you had not saved is back.' : a?.largerType ? 'Text is a little larger here than it was: the canvas has a largest size.' : '');
  let saving = $state(false);
  /** Why the last save did not go through, until the player goes on. */
  let note = $state.raw<ArrangeRefused | null>(null);
  let winH = $state(typeof window === 'undefined' ? 1080 : window.innerHeight);
  let winW = $state(typeof window === 'undefined' ? 1920 : window.innerWidth);
  /** The parts drawer: open at once on an empty page (New overlay on screen). */
  let drawer = $state(!!a && !(a.draft ?? a.start).pages[a.page]?.parts.length);
  let canvas = $state<OverlayCanvas | null>(null);
  let bar = $state<HTMLDivElement | null>(null);
  let drawerPlate = $state<HTMLElement | null>(null);

  const d = $derived(hist?.now ?? null);
  const parts = $derived(d?.pages[page]?.parts ?? []);
  /** The cockpit guides picked in the editor, on this monitor. */
  const zones = $derived(a?.cockpit && d ? cockpitZones(a.cockpit.ship, a.cockpit.fov, d) : []);
  const part = $derived(parts.find((p) => p.id === selected) ?? null);
  const names = (p: OverlayPart) => partName(p, (ref) => panelFor(ref, a!.panels));
  /** Whether each need is met now; null: every one (a sample). */
  let facts = $state.raw<NeedFacts | null>(a?.facts ?? null);
  const offered = $derived(gate(a?.catalogue ?? [], (r) => r.needs ?? [], facts ? metFrom(facts) : ALL_MET));

  /** Look options offered live in Build on screen: maker auto, built-ins, and any user looks passed in the kit. */
  const lookChoices = $derived.by(() => {
    const out: { id: string; label: string }[] = [{ id: THEME_MAKER, label: "Ship maker's colours" }];
    for (const [id, l] of Object.entries(a?.looks ?? {})) if (!Object.hasOwn(BUILTIN_LOOKS, id)) out.push({ id, label: l.name });
    for (const id of BUILTIN_LOOK_IDS) {
      const l = BUILTIN_LOOKS[id];
      if (l) out.push({ id, label: l.name });
    }
    return out;
  });
  function setLook(id: string) {
    if (!d) return;
    const next: OverlayDesign = id === THEME_MAKER ? { ...d, follow_maker: true } : (({ follow_maker: _f, ...rest }) => ({ ...rest, look: id }))(d);
    const label = lookChoices.find((c) => c.id === id)?.label ?? id;
    commit(next, `Look set to ${label}.`);
  }

  function commit(next: OverlayDesign | null, words: string, key: string | null = null) {
    say = words;
    if (hist && next) hist = record(hist, next, key);
  }
  /** An edit of the overlay's own (overlayEdit.ts): kept, said, and its part selected. */
  function edit(r: PartEdit) {
    say = r.say;
    if (!hist || !r.design) return;
    hist = record(seal(hist), r.design);
    if (r.id) selected = r.id;
  }
  function place(id: string, r: PartRect, how: 'move' | 'size', scale?: number) {
    if (!d) return;
    const n = placePart(d, page, id, r, names, scale);
    commit(n.design, n.say, `${how}-${page}-${id}`);
  }
  /** The Size stepper: each press a step to undo. */
  function size(to: number) {
    if (!d || !selected) return;
    const n = sizePart(d, page, selected, to, names);
    if (n) commit(n.design, n.say);
  }
  function takeOff(id: string) {
    if (!d) return;
    const n = takeOffPart(d, page, id, names);
    commit(n.design, n.say);
    selected = null;
  }
  /** From the drawer: where it was let go, or away from the screen's middle, the bar and the drawer. */
  function add(it: PartOffer, at?: { x: number; y: number }) {
    if (!d) return;
    const avoid = [bar, drawerPlate].flatMap((e) => {
      const r = e && canvas?.boxOf(e.getBoundingClientRect());
      return r ? [r] : [];
    });
    edit(addOffer(d, page, it, at, true, avoid));
  }
  function patch(p: Parameters<typeof patchPart>[3], words: string) {
    if (d && selected) commit(patchPart(d, page, selected, p), words);
  }
  const duplicate = () => d && selected && edit(copyPart(d, page, selected, names));
  const order = (by: 1 | -1) => d && selected && edit(stepPart(d, page, selected, by, names));
  function back(to: typeof undo) {
    if (hist) hist = to(hist);
    say = '';
    if (selected && !hist?.now.pages[page]?.parts.some((p) => p.id === selected)) selected = null;
  }

  /** To the app, which saves it. It answers with a refusal, or by ending this. `open`: the editor after. */
  let wantOpen = false;
  async function save(copy: boolean, force: boolean, open: boolean) {
    if (!a || !d || saving) return;
    // Save over it after a conflict keeps what Save and open asked.
    wantOpen = force ? wantOpen : open;
    saving = true;
    note = null;
    say = 'Saving.';
    try {
      await gameOverlayApi.arrangeSave(a.session, d, copy, force, wantOpen && !copy);
    } catch (e) {
      saving = false;
      say = '';
      note = { why: 'error', message: `Not saved: ${e instanceof Error ? e.message : 'the app did not answer.'}` };
    }
  }
  $effect(() => {
    if (!refused) return;
    saving = false;
    note = refused;
    say = '';
  });
  /** Esc keeps what was changed, also in the last second; with every change undone there is nothing to keep. */
  async function end(why: 'cancel' | 'esc' | 'editor') {
    if (!a) return;
    const keep = why === 'esc' && !sameJson(d, a.start);
    // It ends whatever becomes of the beat.
    if (keep && !sameJson(d, sent)) await Promise.race([beat(), new Promise((r) => setTimeout(r, 300))]);
    // Refused only when it ended already.
    await gameOverlayApi.arrangeEnd(a.session, keep ? 'esc' : why === 'editor' ? 'editor' : 'cancel').catch(() => {});
  }

  // ---- A part carried from the drawer onto the screen (pointer events) -------------------------
  let carry = $state<{ label: string; x: number; y: number } | null>(null);
  let pending: { sx: number; sy: number; it: PartOffer; pid: number; touch: boolean } | null = null;
  function grab(e: PointerEvent, it: PartOffer) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    pending = { sx: e.clientX, sy: e.clientY, it, pid: e.pointerId, touch: e.pointerType === 'touch' };
    window.addEventListener('pointermove', cMove);
    window.addEventListener('pointerup', cUp);
    window.addEventListener('pointercancel', cEnd);
  }
  function cMove(e: PointerEvent) {
    if (!pending || pending.pid !== e.pointerId) return;
    if (!carry && Math.hypot(e.clientX - pending.sx, e.clientY - pending.sy) < 6) return;
    // On touch the list scrolls up and down; a sideways drag carries.
    if (!carry && pending.touch && Math.abs(e.clientX - pending.sx) < Math.abs(e.clientY - pending.sy)) return cEnd();
    carry = { label: pending.it.name, x: e.clientX, y: e.clientY };
  }
  /** Let go on the screen: the part's middle there. On the chrome: nothing. */
  function cUp(e: PointerEvent) {
    const p = pending;
    if (p && carry) {
      // A click that follows this let-go is not a second add.
      window.addEventListener('click', swallow, true);
      setTimeout(() => window.removeEventListener('click', swallow, true), 0);
      const over = document.elementFromPoint(e.clientX, e.clientY);
      const where = over?.closest('[data-arrange-chrome]') ? null : canvas?.pointAt(e.clientX, e.clientY);
      if (where) add(p.it, where);
      else say = 'Let go over the bar or a plate: nothing added.';
    }
    cEnd();
  }
  function swallow(c: MouseEvent) {
    c.stopPropagation();
    c.preventDefault();
  }
  function cEnd() {
    pending = null;
    carry = null;
    window.removeEventListener('pointermove', cMove);
    window.removeEventListener('pointerup', cUp);
    window.removeEventListener('pointercancel', cEnd);
  }

  /** Where the drawer starts while it was never moved: the left edge, below the bar. */
  function drawerStart(_vw: number, _vh: number): { x: number; y: number } {
    const b = bar?.getBoundingClientRect();
    return { x: 16, y: b && b.left < 16 + 340 + 8 ? Math.round(b.bottom + 8) : 16 };
  }
  /** Where the inspector starts while it was never moved: away from the part, below the bar. */
  function inspectorAt(vw: number, _vh: number, w: number): { x: number; y: number } {
    const b = bar?.getBoundingClientRect();
    const r = drawerPlate?.getBoundingClientRect();
    const mid = part ? part.x + part.w / 2 : 0;
    const at = inspectorStart(mid, w, vw, b ? Math.round(b.bottom + 8) : 96, drawer && r ? { x: r.left, w: r.width } : null);
    // Beside the bar it may sit higher, when the bar is not over that side.
    return b && (at.x + w < b.left || at.x > b.right) ? { ...at, y: 16 } : at;
  }

  /** A pointer or a key since the last beat: the app ends it after two minutes without. */
  let active = false;
  /** What the app holds of the unsaved arrangement. */
  let sent: OverlayDesign | null = a?.draft ?? a?.start ?? null;
  function beat(): Promise<unknown> | undefined {
    if (!a) return;
    const draft = d && !sameJson(d, sent) ? d : null;
    const was = active;
    active = false;
    if (draft) sent = draft;
    return gameOverlayApi.arrangeBeat(a.session, was, draft).catch(() => {});
  }
  function input() {
    active = true;
  }
  function pressed() {
    input();
    // Each drag is a step of its own to undo.
    if (hist) hist = seal(hist);
  }
  /** A drag is over: told at once, so an end from outside keeps it too. */
  function released() {
    void tick().then(() => !sameJson(d, sent) && beat());
  }
  /** Where a key goes to a field of its own: the search, a select, a checkbox or radio. */
  const inField = (t: EventTarget | null) => t instanceof HTMLElement && !!t.closest('input, select, textarea');
  function key(e: KeyboardEvent) {
    input();
    const t = e.target;
    // In the drawer's search: Esc clears its words first, Ctrl+Z undoes typing (ArrangeDrawer.svelte).
    const typing = t instanceof HTMLInputElement && t.type === 'search';
    if (typing && (e.key !== 'Escape' || t.value)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      // What is open closes first, then it ends.
      if (selected) return void (selected = null);
      if (drawer) return void (drawer = false);
      return void end('esc');
    }
    if (saving) return;
    // On a part the canvas takes Delete itself; elsewhere outside a field it is the selected part's.
    if ((e.key === 'Delete' || e.key === 'Backspace') && selected && !inField(t) && !(t instanceof HTMLElement && t.closest('[data-part]'))) {
      e.preventDefault();
      return takeOff(selected);
    }
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === 'd' && selected) {
      e.preventDefault();
      return void duplicate();
    }
    if (k !== 'z' && k !== 'y') return;
    e.preventDefault();
    back(k === 'y' || e.shiftKey ? redo : undo);
  }

  // Joining or leaving a room, a plugin's switch: the drawer follows at once.
  onMount(() => {
    if (!facts) return;
    let ended = false;
    const offs: (() => void)[] = [];
    void getTransport()
      .then((t) => Promise.all([t.onPlugins((l) => facts && (facts = factsFromPlugins(facts, l))), t.onRelay((e) => facts && (facts = factsFromRelay(facts, e)))]))
      .then((fs) => (ended ? fs.forEach((f) => f()) : offs.push(...fs)))
      .catch((e: unknown) => console.error('the parts drawer cannot follow what the parts need:', e));
    return () => {
      ended = true;
      offs.forEach((f) => f());
    };
  });

  onMount(() => {
    if (!a) {
      console.error('building on screen cannot start: the message was not read');
      return;
    }
    const on = { capture: true, passive: true } as const;
    window.addEventListener('pointermove', input, on);
    window.addEventListener('wheel', input, on);
    window.addEventListener('pointerdown', pressed, on);
    window.addEventListener('pointerup', released, on);
    window.addEventListener('keydown', key, true);
    // The first one shows the window and gives it the mouse, so only once the parts are drawn.
    void tick().then(beat);
    const h = setInterval(beat, BEAT_MS);
    return () => {
      clearInterval(h);
      cEnd();
      window.removeEventListener('pointermove', input, on);
      window.removeEventListener('wheel', input, on);
      window.removeEventListener('pointerdown', pressed, on);
      window.removeEventListener('pointerup', released, on);
      window.removeEventListener('keydown', key, true);
    };
  });
</script>

<svelte:window bind:innerHeight={winH} bind:innerWidth={winW} />

{#if a && d && hist}
  <!-- Its own right-click menu has nothing to offer here. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="ar" data-arrange oncontextmenu={(e) => e.preventDefault()}>
    <div class="ar-canvas" inert={saving}>
      <OverlayCanvas
        bind:this={canvas}
        design={d}
        {page}
        {names}
        sample={SAMPLE}
        hidden="faint"
        {selected}
        {zones}
        maxHeight={winH}
        panels={a.panels}
        looks={a.looks}
        team={ARRANGE_TEAM}
        bare
        onselect={(id) => (selected = id)}
        onplace={place}
        onremove={takeOff}
      />
    </div>
    <div data-arrange-chrome>
      <ArrangeBar
        bind:bar
        name={d.name}
        pages={d.pages}
        {page}
        look={d.follow_maker ? THEME_MAKER : d.look}
        {lookChoices}
        onlook={setLook}
        {drawer}
        changed={!sameJson(d, a.start)}
        canUndo={canUndo(hist)}
        canRedo={canRedo(hist)}
        {saving}
        {say}
        {idle}
        {note}
        inObs={a.inObs}
        keys={a.keys}
        onpage={(i) => ((page = i), (selected = null))}
        onparts={() => (drawer = !drawer)}
        onundo={() => back(undo)}
        onredo={() => back(redo)}
        onsave={(copy, force, open) => void save(copy, force, open)}
        oneditor={() => void end('editor')}
        onkeep={() => (note = null)}
        oncancel={() => void end('cancel')}
      />
      {#if drawer && !saving}
        <ArrangeDrawer bind:plate={drawerPlate} catalogue={offered.offered} foot={offered.foot} count={parts.length} keys={a.keys} start={drawerStart} onadd={(it) => add(it)} ongrab={grab} onclose={() => (drawer = false)} />
      {/if}
      {#if part && !saving}
        {@const panel = part.panel ? panelFor(part.panel, a.panels) : null}
        {#key part.id}
          <ArrangeInspector
            {part}
            name={names(part)}
            {panel}
            order={parts.indexOf(part)}
            count={parts.length}
            disabled={saving}
            start={inspectorAt}
            onsize={size}
            oneffect={(e: Effect) => patch({ effect: e }, `${names(part)}: ${e === 'none' ? 'no effect' : e}.`)}
            onshow={(r: Rule | undefined) => patch({ show: r }, r ? `${names(part)} shows only then now.` : `${names(part)} always shows now.`)}
            onparty={(o: PartyOpts | undefined) => patch({ party: o }, o ? `${names(part)}: its own party list settings.` : `${names(part)}: the panel's party list settings.`)}
            onduplicate={duplicate}
            onorder={order}
            onremove={() => takeOff(part.id)}
            onclose={() => (selected = null)}
          />
        {/key}
      {/if}
    </div>
    {#if carry}<div class="ar-carry" style:left="{carry.x}px" style:top="{carry.y}px" aria-hidden="true">{carry.label}</div>{/if}
  </div>
{/if}

<style>
  .ar {
    --primary: #52d6ff;
    --ring: #52d6ff;
    --background: #0a0e14;
    /* The arranging chrome only (handles, the picked frame, the bar, its words): values of the
       overlay interface system shared with the owner. 0.92 keeps every grade of text at 4.5:1 over
       a white planet; never lower. The overlay's own panels do not use these. */
    --arr-fill: rgb(8 17 26 / 0.92);
    --arr-text: #eaf6fb;
    --arr-text-2: #b9cdd8;
    --arr-key: #8fa8b6;
    --arr-accent: #5fd8f5;
    --arr-accent-hover: #8eeaff;
    --arr-accent-press: #47c3e6;
    --arr-on-accent: #04080d;
    --arr-line-panel: rgb(95 216 245 / 0.16);
    --arr-line-control: rgb(95 216 245 / 0.48);
    --arr-line-hover: rgb(95 216 245 / 0.62);
    --arr-raised: #0c1822;
    --arr-hover: rgb(95 216 245 / 0.08);
    --arr-press: rgb(95 216 245 / 0.14);
    --arr-chosen: rgb(95 216 245 / 0.2);
    --arr-focus: #ffd84d;
    --arr-ok: #45e29b;
    --arr-warn: #ffb63f;
    --arr-danger: #ff4c5f;
    --arr-shadow: rgb(4 8 13 / 0.6);
    --arr-ease: cubic-bezier(0.2, 0, 0, 1);
    --arr-fast: 120ms;
    /* Shell motion's values (app.css --motion-*, lib/motion.ts): a state 200 ms, a plate 240 ms. */
    --arr-base: 200ms;
    --arr-slow: 240ms;
    position: fixed;
    inset: 0;
    /* Not quite see-through: Windows hands a click on nothing at all to the window below. */
    background: rgb(4 8 13 / 0.02);
    font-family: 'Inter Variable', system-ui, sans-serif;
    -webkit-user-select: none;
    user-select: none;
  }
  /* The edge of the screen says that the mouse is not the game's now. */
  .ar::after {
    content: '';
    position: absolute;
    inset: 0;
    box-shadow:
      inset 0 0 0 2px var(--arr-accent),
      inset 0 0 0 3px var(--arr-shadow);
    pointer-events: none;
  }
  /* The part carried from the drawer, under the pointer. */
  .ar-carry {
    position: fixed;
    z-index: 6;
    padding: 8px 12px;
    border: 1px solid var(--arr-accent);
    background: var(--arr-fill);
    color: var(--arr-text);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    transform: translate(12px, 12px);
    pointer-events: none;
  }
  @media (prefers-reduced-transparency: reduce) {
    .ar {
      --arr-fill: #08111a;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ar {
      --arr-fast: 0ms;
      --arr-base: 0ms;
      --arr-slow: 0ms;
    }
  }
</style>
