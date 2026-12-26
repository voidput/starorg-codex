<script lang="ts">
  /**
   * Arrange on screen (docs/plans/specs/game-overlay.md): the overlay's parts moved and sized in
   * place, over the game, in the game overlay's own window. The overlay editor's canvas, edits and
   * undo; made-up values and teammates only. It saves nothing: the design goes to the app, which
   * saves it and then ends this.
   *
   * It says "still here" once a second. Without that the app takes the mouse away from this window
   * by itself, so a page that hangs never keeps the game from its clicks. Esc always ends it.
   */
  import { onMount, tick, untrack } from 'svelte';
  import ArrangeBar from './ArrangeBar.svelte';
  import OverlayCanvas from './OverlayCanvas.svelte';
  import { gameOverlayApi } from '@/lib/contract/gameOverlay';
  import { sameJson } from '@/lib/designer/editor';
  import type { ArrangeRefused } from '@/lib/designer/gameOverlayPage';
  import { canRedo, canUndo, record, redo, seal, startHistory, undo, type History } from '@/lib/designer/history';
  import { ARRANGE_TEAM, readStart } from '@/lib/designer/overlayArrange';
  import { partName, type OverlayDesign, type OverlayPart, type PartRect } from '@/lib/designer/overlayDesigns';
  import { addOffer, placePart, sizePart, takeOffPart, type PartOffer } from '@/lib/designer/overlayEdit';
  import { overlaySample } from '@/lib/designer/overlayUse';
  import { PREVIEW_T, panelFor } from '@/lib/designer/viewer';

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

  const d = $derived(hist?.now ?? null);
  const part = $derived(d?.pages[page]?.parts.find((p) => p.id === selected) ?? null);
  const names = (p: OverlayPart) => partName(p, (ref) => panelFor(ref, a!.panels));

  function commit(next: OverlayDesign | null, words: string, key: string | null = null) {
    say = words;
    if (hist && next) hist = record(hist, next, key);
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
  function add(it: PartOffer) {
    if (!d) return;
    const r = addOffer(d, page, it);
    commit(r.design, r.say);
    if (r.id) selected = r.id;
  }
  function back(to: typeof undo) {
    if (hist) hist = to(hist);
    say = '';
  }

  /** To the app, which saves it. It answers with a refusal, or by ending this. */
  async function save(copy: boolean, force: boolean) {
    if (!a || !d || saving) return;
    saving = true;
    note = null;
    say = 'Saving.';
    try {
      await gameOverlayApi.arrangeSave(a.session, d, copy, force);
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
  /** Esc keeps what was moved, also in the last second; with every change undone there is nothing to keep. */
  async function end(why: 'cancel' | 'esc') {
    if (!a) return;
    const keep = why === 'esc' && !sameJson(d, a.start);
    // It ends whatever becomes of the beat.
    if (keep && !sameJson(d, sent)) await Promise.race([beat(), new Promise((r) => setTimeout(r, 300))]);
    // Refused only when it ended already.
    await gameOverlayApi.arrangeEnd(a.session, keep ? 'esc' : 'cancel').catch(() => {});
  }

  /** A pointer or a key since the last beat: the app ends arranging after two minutes without. */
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
  function key(e: KeyboardEvent) {
    input();
    // In the search of Add panel: Esc clears it first, Ctrl+Z undoes typing (ArrangeBar.svelte).
    const typing = e.target instanceof HTMLInputElement && e.target.type === 'search';
    if (typing && (e.key !== 'Escape' || e.target.value)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      return void end('esc');
    }
    if (!(e.ctrlKey || e.metaKey) || saving) return;
    const k = e.key.toLowerCase();
    if (k !== 'z' && k !== 'y') return;
    e.preventDefault();
    back(k === 'y' || e.shiftKey ? redo : undo);
  }

  onMount(() => {
    if (!a) {
      console.error('arranging cannot start: the message was not read');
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
      window.removeEventListener('pointermove', input, on);
      window.removeEventListener('wheel', input, on);
      window.removeEventListener('pointerdown', pressed, on);
      window.removeEventListener('pointerup', released, on);
      window.removeEventListener('keydown', key, true);
    };
  });
</script>

<svelte:window bind:innerHeight={winH} />

{#if a && d && hist}
  <!-- Its own right-click menu has nothing to offer here. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="ar" data-arrange oncontextmenu={(e) => e.preventDefault()}>
    <div class="ar-canvas" inert={saving}>
      <OverlayCanvas
        design={d}
        {page}
        {names}
        sample={SAMPLE}
        hidden="faint"
        {selected}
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
    <ArrangeBar
      name={d.name}
      pages={d.pages}
      {page}
      catalogue={a.catalogue}
      chosen={part ? names(part) : null}
      size={part ? (part.scale ?? 1) : null}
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
      onadd={add}
      onremove={() => selected && takeOff(selected)}
      onsize={size}
      onundo={() => back(undo)}
      onredo={() => back(redo)}
      onsave={(copy, force) => void save(copy, force)}
      onkeep={() => (note = null)}
      oncancel={() => void end('cancel')}
    />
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
    --arr-ease: cubic-bezier(0.22, 1, 0.36, 1);
    --arr-fast: 120ms;
    position: fixed;
    inset: 0;
    /* Not quite see-through: Windows hands a click on nothing at all to the window below. */
    background: rgb(4 8 13 / 0.02);
    font-family: 'Inter Variable', system-ui, sans-serif;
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
  @media (prefers-reduced-transparency: reduce) {
    .ar {
      --arr-fill: #08111a;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ar {
      --arr-fast: 0ms;
    }
  }
</style>
