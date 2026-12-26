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
  import { addOffer, placePart, takeOffPart, type PartOffer } from '@/lib/designer/overlayEdit';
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
  function place(id: string, r: PartRect, how: 'move' | 'size') {
    if (!d) return;
    const n = placePart(d, page, id, r, names);
    commit(n.design, n.say, `${how}-${page}-${id}`);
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
  function end(why: 'cancel' | 'esc') {
    // Refused only when it ended already.
    if (a) void gameOverlayApi.arrangeEnd(a.session, why).catch(() => {});
  }

  /** A pointer or a key since the last beat: the app ends arranging after two minutes without. */
  let active = false;
  /** What the app holds of the unsaved arrangement. */
  let sent: OverlayDesign | null = a?.draft ?? a?.start ?? null;
  function beat() {
    if (!a) return;
    const draft = d && !sameJson(d, sent) ? d : null;
    const was = active;
    active = false;
    if (draft) sent = draft;
    void gameOverlayApi.arrangeBeat(a.session, was, draft).catch(() => {});
  }
  function input() {
    active = true;
  }
  function pressed() {
    input();
    // Each drag is a step of its own to undo.
    if (hist) hist = seal(hist);
  }
  function key(e: KeyboardEvent) {
    input();
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      return end('esc');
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
    window.addEventListener('keydown', key, true);
    // The first one shows the window and gives it the mouse, so only once the parts are drawn.
    void tick().then(beat);
    const h = setInterval(beat, BEAT_MS);
    return () => {
      clearInterval(h);
      window.removeEventListener('pointermove', input, on);
      window.removeEventListener('wheel', input, on);
      window.removeEventListener('pointerdown', pressed, on);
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
      onundo={() => back(undo)}
      onredo={() => back(redo)}
      onsave={(copy, force) => void save(copy, force)}
      onkeep={() => (note = null)}
      oncancel={() => end('cancel')}
    />
  </div>
{/if}

<style>
  .ar {
    --primary: #52d6ff;
    --ring: #52d6ff;
    --background: #0a0e14;
    position: fixed;
    inset: 0;
    /* Not quite see-through: Windows hands a click on nothing at all to the window below. */
    background: rgb(0 0 0 / 0.02);
    font-family: 'Inter Variable', system-ui, sans-serif;
    user-select: none;
  }
  /* The edge of the screen says that the mouse is not the game's now. */
  .ar::after {
    content: '';
    position: absolute;
    inset: 0;
    box-shadow:
      inset 0 0 0 2px var(--primary),
      inset 0 0 0 3px rgb(0 0 0 / 0.6);
    pointer-events: none;
  }
</style>
