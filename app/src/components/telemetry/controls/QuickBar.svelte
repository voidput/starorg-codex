<script lang="ts">
  /**
   * The quick-actions bar (docs/plans/specs/telemetry-interactive-cockpit.md, 2.2): one row of
   * stateful action buttons (ActionButton.svelte) for what the player does now. Sticky under the
   * tabs on the main window's Live telemetry page, pinned at the bottom of the display window's
   * pages and of a paired device's page.
   *
   * - `role="toolbar"` with a roving tabindex: Tab enters once, Left / Right / Home / End move.
   * - The set shown is the one for the control context (lib/cockpit/controlSets.ts
   *   `controlContext`), else `default`, labelled "Set: Flight". A change of context waits until
   *   the bar has not been touched for 10 s, counted again from every touch (`setSwitchWait`), so
   *   a set never changes under a finger.
   * - At most 16 actions a set; actions the game does not list now are skipped here and kept in
   *   the set. It scrolls sideways when full and never wraps: one row, two on an upright panel.
   * - Not ready: the reason as text (two words on a touch panel, whose Actions page says the rest;
   *   the main window's sentence, up to two lines), no button, and no polling: the store is held
   *   only while buttons are drawn. A replay playing and a stale link (no frame for 3 s while
   *   connected) are reasons too, as on the cockpit. No hotkey ever presses anything.
   * - Its own status line (screen readers only) speaks each answer while no Actions page or tab
   *   with its own is on screen (`controls.statusLines`). Hidden on the Actions page (DisplayShell
   *   `belowOn`), which holds every button of the bar.
   * - Not ready on a touch panel: one slim line (the reason), no Edit bar.
   * - "Edit bar" opens the editor sheet (QuickBarEditor.svelte). Each surface has its own bar
   *   (`surface`); a device keeps its own in its own storage.
   * - `brief` (the main window's Live page): not ready, the reason is the short word in one small
   *   line (the whole sentence in its title and for screen readers, and shown by a "Why?" button
   *   for keyboard and touch, as on foot no cockpit line says it); Edit bar is a small button.
   */
  import Pencil from '@lucide/svelte/icons/pencil';
  import ActionButton from './ActionButton.svelte';
  import QuickBarEditor from './QuickBarEditor.svelte';
  import { untrack } from 'svelte';
  import { cellsOf, controlContext, CONTEXT_WORD, setSwitchWait, type BarSetId, type ControlContext } from '@/lib/cockpit/controlSets';
  import { NO_ACTIONS_YET, padReadyText } from '@/lib/actionsPad';
  import { readyWord } from '@/lib/cockpit/press';
  import { barOf, setOf, type BarSurface } from '@/lib/cockpit/store';
  import { FOOT_ICON } from '@/lib/cockpit/footIcons';
  import { controls } from '@/lib/stores/controls.svelte';
  import { quickBars } from '@/lib/stores/quickbar.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { cn } from '@/lib/utils';

  let { surface, touch = false, brief = false, class: klass = '' }: { surface: BarSurface; touch?: boolean; brief?: boolean; class?: string } = $props();

  const live = $derived<ControlContext | null>(telemetry.replay ? null : controlContext(telemetry.context, telemetry.frame?.snapshot));
  let shown = $state<ControlContext | null>(null);
  let started = false;
  // The latest touch, reactive: each touch starts the idle wait over (controlSets.ts `setSwitchWait`).
  let touchedAt = $state(0);
  // The context's set, once the bar has been left alone for 10 s (at once the first time).
  $effect(() => {
    const want = live;
    const wait = setSwitchWait({ want, shown: untrack(() => shown), touchedAt, now: Date.now(), first: !started });
    started = true;
    if (wait === null) return;
    if (wait === 0) {
      shown = want;
      return;
    }
    const t = setTimeout(() => (shown = want), wait);
    return () => clearTimeout(t);
  });
  const touched = () => (touchedAt = Date.now());

  const bar = $derived(barOf(quickBars.doc, surface));
  const setId = $derived<BarSetId>(shown ?? 'default');
  const ids = $derived(setOf(bar, setId));
  const visible = $derived(ids.filter((a) => controls.listed.has(a) || controls.pcOnly.includes(a)));
  const cells = $derived(cellsOf(visible));
  /** Why nothing can be pressed: a replay plays (nothing goes to the game), else the readiness
   *  (the short word on a touch panel, whose Actions page says the rest: the bar is hidden there;
   *  the Actions page's sentence on the main window), else the link is up but no frame came for
   *  3 s (the states shown would be old): the cockpit's own reasons, in its words. */
  const why = $derived(
    telemetry.replay
      ? 'Replay: nothing is sent to the game'
      : ((touch ? readyWord(controls.ready, controls.kind) : padReadyText(controls.ready, controls.kind, 'main')) ??
          (telemetry.frameStale && !!telemetry.frame && telemetry.link.state === 'connected' ? 'Link stale: no new data from the game' : null)),
  );
  const drawsButtons = $derived(!why && !controls.loadError && !!controls.list && cells.length > 0);
  /** A touch panel that cannot press now: one short line with the reason (the cockpit and the
   *  Actions page say the rest), no Edit bar, so the pages get the room back. */
  const slim = $derived(touch && !!why);
  /** `brief`: the reason's short word (a replay or a stale link keep their own short line). */
  const whyShort = $derived(brief && why && !telemetry.replay ? (readyWord(controls.ready, controls.kind) ?? why) : why);
  const small = $derived(brief && !!why);
  /** `brief`: the whole reason opened by its "Why?" button (keyboard and touch have no tooltip; on foot no cockpit line says it). */
  let whyOpen = $state(false);

  // Poll the control states while the bar draws at least one button (not while it shows a reason).
  $effect(() => {
    if (drawsButtons) return controls.hold();
  });

  let editOpen = $state(false);
  let editBtn = $state<HTMLButtonElement | null>(null);

  // ---- roving tabindex -------------------------------------------------------------------------
  let el = $state<HTMLDivElement | null>(null);
  let current = 0;
  const items = () => (el ? [...el.querySelectorAll<HTMLElement>('button')] : []);
  function sync() {
    const all = items();
    if (!all.length) return;
    current = Math.min(current, all.length - 1);
    all.forEach((b, i) => b.setAttribute('tabindex', i === current ? '0' : '-1'));
  }
  $effect(() => {
    void cells;
    void why;
    void controls.list;
    queueMicrotask(sync);
  });
  function onKey(e: KeyboardEvent) {
    const all = items();
    const i = all.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    let to = i;
    if (e.key === 'ArrowRight') to = Math.min(all.length - 1, i + 1);
    else if (e.key === 'ArrowLeft') to = Math.max(0, i - 1);
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = all.length - 1;
    else return;
    e.preventDefault();
    current = to;
    sync();
    all[to]?.focus();
    all[to]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  function onFocus(e: FocusEvent) {
    const i = items().indexOf(e.target as HTMLElement);
    if (i >= 0 && i !== current) {
      current = i;
      sync();
    }
  }
</script>

<div
  bind:this={el}
  class={cn('qb @container/qb bg-background/95 flex min-w-0 items-center gap-2 border-t px-2', slim || small ? 'qb-slim py-1' : 'py-2', touch && 'qb-touch', klass)}
  role="toolbar"
  aria-label="Quick actions"
  aria-orientation="horizontal"
  tabindex="-1"
  data-quickbar={surface}
  onkeydown={onKey}
  onfocusin={onFocus}
  onpointerdown={touched}
  onkeydowncapture={touched}
>
  {#if why && small}
    <p id="{surface}-quick-why" class={cn('text-muted-foreground min-w-0 text-[12px]', whyShort !== why ? 'flex-initial' : 'flex-1', !whyOpen && 'truncate')} role="status" title={why}><span class="text-foreground font-medium">Quick actions:</span> {#if whyOpen}{why}{:else}<span aria-hidden="true">{whyShort}</span><span class="sr-only">{why}</span>{/if}</p>
    {#if whyShort !== why}
      <button type="button" class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 mr-auto shrink-0 cursor-pointer rounded-sm text-[12px] underline underline-offset-2 transition-colors duration-[120ms] outline-none focus-visible:ring-2 motion-reduce:transition-none" aria-expanded={whyOpen} aria-controls="{surface}-quick-why" onclick={() => (whyOpen = !whyOpen)}>{whyOpen ? 'Less' : 'Why?'}</button>
    {/if}
  {:else if why}
    <p class={cn('text-muted-foreground min-w-0 flex-1 leading-snug', slim ? 'truncate text-[13px]' : 'line-clamp-3 text-[14px]')} role="status" title={why}>{why}</p>
  {:else if controls.loadError}
    <p class="text-warning min-w-0 flex-1 truncate text-[14px]" role="status">The game's actions could not be read.</p>
  {:else if !controls.list}
    <p class="text-muted-foreground min-w-0 flex-1 truncate text-[14px]" role="status">Reading the game's actions…</p>
  {:else if !cells.length}
    <p class="text-muted-foreground line-clamp-2 min-w-0 flex-1 text-[14px] leading-snug" title={controls.list.actions.length ? undefined : NO_ACTIONS_YET}>{controls.list.actions.length ? 'None of this set is listed by the game now.' : NO_ACTIONS_YET}</p>
  {:else}
    <span class="text-muted-foreground hidden shrink-0 text-[12px] @min-[640px]/qb:inline">Set: {CONTEXT_WORD[setId]}</span>
    <div class="qb-scroll min-w-0 flex-1">
      {#each cells as c (c.kind === 'one' ? c.action : `row:${c.group}`)}
        <ActionButton cell={c} size="bar" class="qb-cell" icon={c.kind === 'one' ? (FOOT_ICON[c.action] ?? null) : null} />
      {/each}
    </div>
  {/if}
  {#if controls.statusLines === 0}
    <!-- The answer, spoken once: the bar's own status line while no Actions page or tab shows one. -->
    <p class="sr-only" role="status" aria-live="polite" data-qb-status>{controls.status?.text ?? ''}</p>
  {/if}
  {#if !slim}
    <button
      bind:this={editBtn}
      type="button"
      class={cn('bg-card focus-visible:ring-ring/60 inline-flex shrink-0 items-center gap-1.5 rounded-lg border font-medium outline-none focus-visible:ring-2', small ? 'min-h-8 px-2.5 text-[12px] pointer-coarse:min-h-11' : 'min-h-11 px-3 text-[14px]')}
      onclick={() => (editOpen = true)}
    >
      <Pencil class="size-4" aria-hidden="true" /> <span class="qb-edit-text">Edit bar</span>
    </button>
  {/if}
</div>

<QuickBarEditor bind:open={editOpen} {surface} initialSet={setId} />

<style>
  .qb-scroll {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: max-content;
    grid-template-rows: auto;
    gap: 8px;
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    scrollbar-width: thin;
    padding-bottom: 2px;
  }
  .qb-scroll :global(.qb-cell) {
    min-width: 7rem;
  }
  .qb-scroll :global(.qb-cell:not(.ab-row)) {
    max-width: 16rem;
  }
  /* An upright panel: two rows, never more. */
  @media (orientation: portrait) and (min-height: 1000px) {
    .qb-touch .qb-scroll {
      grid-template-rows: auto auto;
    }
  }
  @container qb (max-width: 520px) {
    .qb-edit-text {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
      white-space: nowrap;
    }
  }
</style>
