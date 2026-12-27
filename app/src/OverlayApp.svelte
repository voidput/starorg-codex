<script lang="ts">
  /**
   * The stream overlay page (docs/plans/specs/obs-overlay.md): one OBS Browser Source. Reads
   * its overlay's event stream and draws its widgets in a transparent box of the chosen size.
   * Nothing is drawn while the app has no live data (`idle`) or before the first event; while
   * disconnected every widget hides (or dims) after 5 s. Never a "disconnected" text or
   * spinner. No input, no command, nothing sent back. Alert sounds only where the app's "Play
   * alert sounds in the overlay" is on (lib/overlay/sound.ts).
   *
   * Two looks (`style`): `graphic` (gauges, segmented bars, a shield diagram, framed widgets;
   * the default) and `text` (labels and values with thin bars). With `accent=maker` and the
   * maker served (the overlay's saved accent), the frames take the ship maker's colour and shape.
   */
  import { onDestroy } from 'svelte';
  import OverlayAlerts from '@/components/overlay/OverlayAlerts.svelte';
  import OverlayBar from '@/components/overlay/OverlayBar.svelte';
  import OverlayMission from '@/components/overlay/OverlayMission.svelte';
  import OverlaySession from '@/components/overlay/OverlaySession.svelte';
  import OverlayShip from '@/components/overlay/OverlayShip.svelte';
  import { fitScale, overlayShapeKey } from '@/lib/overlay/fit';
  import { framePos, makerFrame } from '@/lib/overlay/graphic';
  import { ALERT_OUT_MS } from '@/lib/overlay/motion';
  import type { BarPart } from '@/lib/overlay/items';
  import { overlayIdOf } from '@/lib/overlay/options';
  import { addCard, liveCards, overlay, STALE_GRACE_MS } from '@/lib/overlay/state.svelte';
  import { browserDeps, openOverlayStream, shouldReload } from '@/lib/overlay/stream';
  import { overlayPlayer, soundAlert } from '@/lib/overlay/sound';
  import { allowSpeech, playSteps, stopAll, unlock } from '@/lib/alertSound';
  import type { Corner, WidgetName } from '@/lib/overlay/types';

  overlay.url = window.location.href;
  const id = overlayIdOf(window.location.pathname);
  let firstBuild: string | null = null;
  let staleTimer: number | null = null;
  let pruneTimer: number | null = null;

  // Alert sounds, only on an overlay whose "Play alert sounds in the overlay" is on: the cards'
  // sounds through the app's own player. Never this computer's speech (a spoken alert plays its
  // voice pack line, else its stand-in tone).
  allowSpeech(false);
  const player = overlayPlayer({ play: (steps, severity) => playSteps(steps, severity), stopAll });

  const prune = () => {
    pruneTimer = null;
    const now = Date.now();
    overlay.cards = liveCards(overlay.cards, now);
    schedulePrune(now);
  };
  function schedulePrune(now: number) {
    if (pruneTimer !== null || overlay.cards.length === 0) return;
    const next = Math.min(...overlay.cards.map((c) => c.until));
    pruneTimer = window.setTimeout(prune, Math.max(50, next - now));
  }

  const stream = id
    ? openOverlayStream(
        `/o/${id}/events`,
        {
          hello(h) {
            if (!import.meta.env.DEV) {
              let storage: Storage | null = null;
              try {
                storage = window.sessionStorage;
              } catch {
                storage = null;
              }
              if (shouldReload(firstBuild, h.build, storage)) {
                window.location.reload();
                return;
              }
            }
            firstBuild ??= h.build;
            overlay.configure(h.overlay);
          },
          config: (c) => overlay.configure(c),
          state: (link) => (overlay.link = link),
          bar: (b) => overlay.setBar(b),
          alert(a) {
            const now = Date.now();
            overlay.cards = addCard(liveCards(overlay.cards, now), a, now);
            const heard = overlay.sound ? soundAlert(a, now) : null;
            if (heard) {
              unlock();
              player.submit([heard]);
            }
            if (pruneTimer !== null) window.clearTimeout(pruneTimer);
            pruneTimer = null;
            schedulePrune(now);
          },
          mission: (m) => (overlay.mission = m),
          session: (s) => (overlay.session = s),
          connected(on) {
            overlay.connected = on;
            if (staleTimer !== null) window.clearTimeout(staleTimer);
            staleTimer = null;
            if (on) overlay.stale = false;
            else staleTimer = window.setTimeout(() => (overlay.stale = true), STALE_GRACE_MS);
          },
        },
        browserDeps(),
      )
    : null;

  onDestroy(() => {
    player.stop();
    stream?.stop();
    if (staleTimer !== null) window.clearTimeout(staleTimer);
    if (pruneTimer !== null) window.clearTimeout(pruneTimer);
  });

  const c = $derived(overlay.cosmetics);
  const has = (w: WidgetName) => overlay.widgets.includes(w);
  /** `full` (more than one widget): each widget in its own corner, the bar along the bottom. */
  const many = $derived(overlay.widgets.length > 1);
  const fromBottom = (k: Corner) => k === 'bl' || k === 'br' || k === 'bottom';
  const shape = $derived(c && !many && c.w / c.h < 3 ? 'grid' : 'row');
  const plate = $derived(!!c && c.bg > 0);
  const graphic = $derived(c?.style !== 'text');
  /** The parts of the ship bar placed alone, in order. */
  const PARTS: Exclude<BarPart, 'all'>[] = ['shields', 'hull_fuel', 'speed'];
  const parts = $derived(PARTS.filter((p) => has(p)));
  /** The ship maker's frame: only with the maker accent and a maker the app served. */
  const maker = $derived(c?.accent === 'maker' ? makerFrame(overlay.maker, c.theme) : null);
  const pos = $derived(framePos(c?.corner ?? 'center'));
  /** Nothing at all while the app has no live data. */
  const drawn = $derived(overlay.link !== 'idle');
  /**
   * Settled: a moment after the first drawing. Until then a part that appears does so at once (no
   * entrance when the page opens or OBS loads the source); from then on it fades in
   * (lib/overlay/motion.ts reads `data-settled`).
   */
  let settled = $state(false);

  /**
   * The scale in force: the asked one, lowered until every widget fits the box (lib/overlay/fit).
   * Measured again only when what is drawn changes shape (primitives only), not on every value.
   */
  let root = $state<HTMLElement | null>(null);
  /**
   * What decides the widgets' shape, as one string: a new `bar` (up to 4 Hz) is a new object, so
   * an effect reading `overlay.bar?.x` directly would run on every value. A derived string only
   * changes (and only then re-runs the effect) when the shape does.
   */
  const shapeKey = $derived(
    overlayShapeKey({
      cosmetics: c,
      shape,
      many,
      drawn,
      border: maker?.border ?? null,
      bar: overlay.bar,
      mission: overlay.mission,
      session: overlay.session !== null,
      cards: overlay.cards.length,
    }),
  );
  $effect(() => {
    const asked = (c?.scale ?? 100) / 100;
    void shapeKey;
    const el = root;
    if (!el) return;
    let live = true;
    // A card sliding in, leaving (taken out of the flow while it fades) or moving to its new place
    // (`translate`), or a part
    // fading in, is outside its box for a moment: measure once the movement is over, never mid-way
    // (that would lower the scale for good). A transition starts as an empty placeholder
    // animation (no keyframes) and then runs its own: both count as moving.
    const measure = () => {
      if (!live) return;
      const moving = (el.getAnimations?.({ subtree: true }) ?? []).filter((a) => {
        if (a.playState !== 'running' || !(a.effect instanceof KeyframeEffect)) return false;
        const frames = a.effect.getKeyframes();
        return frames.length === 0 || frames.some((k) => 'transform' in k || 'translate' in k);
      });
      // A card on its way out is held in place out of the flow (absolute) until it has gone.
      if (el.querySelector('.ov-card[style*="absolute"]')) {
        window.setTimeout(measure, ALERT_OUT_MS);
        return;
      }
      if (moving.length) void Promise.allSettled(moving.map((a) => a.finished)).then(measure);
      else fitScale(el, asked);
    };
    // After the widgets' own effects have started their movement (a new card's slide).
    const first = window.setTimeout(measure, 0);
    // Text widths change once the font has loaded: measure again then.
    void document.fonts?.ready.then(measure);
    return () => {
      live = false;
      window.clearTimeout(first);
    };
  });

  // The sound switch: on, the audio starts (OBS's browser lets a page start audio by itself;
  // elsewhere it waits for a click); off, anything playing or waiting stops.
  $effect(() => {
    if (overlay.sound) unlock();
    else player.stop();
  });

  // Settled (above): a moment after the first drawing.
  $effect(() => {
    if (!drawn || settled) return;
    const t = window.setTimeout(() => (settled = true), 1000);
    return () => window.clearTimeout(t);
  });
</script>

{#snippet ship(part: BarPart, sh: 'row' | 'grid')}
  {#if graphic}
    <OverlayShip bar={overlay.bar} {part} shape={sh === 'grid' ? 'card' : 'row'} showFoot={c?.foot === 'show'} hits={overlay.hits} peak={overlay.peak} {pos} />
  {:else}
    <OverlayBar bar={overlay.bar} showFoot={c?.foot === 'show'} shape={sh} {plate} {part} />
  {/if}
{/snippet}

{#if c}
  <div
    bind:this={root}
    class="ov-root"
    data-theme={c.theme}
    data-style={c.style}
    data-anim={c.anim}
    data-stale={overlay.stale ? c.stale : undefined}
    data-link={overlay.link}
    data-maker={maker?.id}
    data-maker-border={maker?.border}
    data-maker-glass={maker?.glass ? '' : undefined}
    data-plate-set={c.bg > 0 ? '' : undefined}
    data-settled={settled ? '' : undefined}
    style:width="{c.w}px"
    style:height="{c.h}px"
    style:--ov-bg={c.bg / 100}
    style:--maker-line={maker?.line}
    style:--maker-weight={maker?.weight}
    style:--maker-glass={maker?.glass}
  >
    {#if many}
      <!-- `full`: one grid, so the widgets never overlap at any canvas size. -->
      <div class="ov-full">
        {#if has('mission')}<div class="ov-cell" data-cell="tl">{#if drawn}<OverlayMission mission={overlay.mission} showEmpty={c.empty === 'show'} {plate} {graphic} pos="left" />{/if}</div>{/if}
        {#if has('alerts')}<div class="ov-cell" data-cell="tr"><OverlayAlerts cards={overlay.cards} fromBottom={false} {graphic} side="right" motion={c.anim === 'on'} /></div>{/if}
        {#if has('session')}<div class="ov-cell" data-cell="side">{#if drawn}<OverlaySession session={overlay.session} {plate} {graphic} pos="right" />{/if}</div>{/if}
        {#if has('bar') || parts.length}
          <div class="ov-cell" data-cell="bottom">
            {#if drawn}
              {#if has('bar')}{@render ship('all', 'row')}{/if}
              {#each parts as p (p)}{@render ship(p, 'row')}{/each}
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      {#if drawn && has('mission')}
        <div class="ov-slot" data-corner={c.corner}>
          <OverlayMission mission={overlay.mission} showEmpty={c.empty === 'show'} {plate} {graphic} {pos} />
        </div>
      {/if}
      {#if drawn && has('session')}
        <div class="ov-slot" data-corner={c.corner}>
          <OverlaySession session={overlay.session} {plate} {graphic} {pos} />
        </div>
      {/if}
      {#if drawn && has('bar')}
        <div class="ov-slot" data-corner={c.corner}>{@render ship('all', shape)}</div>
      {/if}
      {#each parts as p (p)}
        {#if drawn}<div class="ov-slot" data-corner={c.corner}>{@render ship(p, shape)}</div>{/if}
      {/each}
      {#if has('alerts')}
        <div class="ov-slot" data-corner={c.corner}>
          <OverlayAlerts cards={overlay.cards} fromBottom={fromBottom(c.corner)} {graphic} side={pos} motion={c.anim === 'on'} />
        </div>
      {/if}
    {/if}
  </div>
{/if}
