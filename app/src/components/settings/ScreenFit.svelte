<script lang="ts">
  /**
   * Game overlay > Where it shows > "On a wider or taller screen": what happens when the overlay's
   * canvas and the monitor have other shapes. A small picture of the monitor with the overlay in
   * it is the control: the two ways as a radio group, and with "Keep the overlay's shape" nine
   * places to click in the picture. Only words and a picture: the saved `fit` and `anchor` are
   * those of before, and the host does the sum (game_overlay/fit.rs).
   */
  import type { GameOverlayPrefs } from '@/lib/contract/gameOverlay';
  import { sameShape, screenPicture } from '@/lib/gameOverlayCard';

  type Fit = GameOverlayPrefs['fit'];
  type Anchor = GameOverlayPrefs['anchor'];
  type Size = { w: number; h: number };

  let {
    fit,
    anchor,
    scale,
    monitor,
    canvas,
    parts,
    onfit,
    onanchor,
  }: {
    fit: Fit;
    anchor: Anchor;
    scale: number;
    /** The chosen monitor's size; null while it is not known. */
    monitor: Size | null;
    /** The overlay's canvas; null while none is chosen. */
    canvas: Size | null;
    /** Its first page's parts, as fractions of the canvas. */
    parts: readonly { x: number; y: number; w: number; h: number }[];
    onfit: (fit: Fit) => void;
    onanchor: (anchor: Anchor) => void;
  } = $props();

  const uid = $props.id();
  const ANCHORS: readonly [Anchor, string][] = [
    ['top-left', 'Top left'],
    ['top', 'Top'],
    ['top-right', 'Top right'],
    ['left', 'Left'],
    ['center', 'Centre'],
    ['right', 'Right'],
    ['bottom-left', 'Bottom left'],
    ['bottom', 'Bottom'],
    ['bottom-right', 'Bottom right'],
  ];
  const WAYS: readonly { id: Fit; label: string; hint: string }[] = [
    { id: 'keep', label: "Keep the overlay's shape", hint: 'Panels stay the size and distance you designed. Pick where the block sits.' },
    { id: 'spread', label: "Spread to the screen's edges", hint: "Panels near an edge move out to the screen's edge. Panels in the middle stay in the middle." },
  ];

  // At first sight of an unknown monitor or no overlay, a 16:9 one.
  const screen = $derived(monitor && monitor.w > 0 && monitor.h > 0 ? monitor : { w: 1920, h: 1080 });
  const shape = $derived(canvas && canvas.w > 0 && canvas.h > 0 ? canvas : { w: 1920, h: 1080 });
  /** Nothing to choose: one shape, and not smaller than the screen. */
  const same = $derived(!!monitor && !!canvas && sameShape(shape, screen) && scale >= 1);
  const picture = $derived(screenPicture(screen, shape, parts, { fit, anchor, scale }));
  // Three rows of places at least 36 px high; a tall monitor no higher than 216 px.
  const pictureH = $derived(Math.min(216, Math.max(108, (320 * screen.h) / screen.w)));
  const pictureW = $derived(Math.min(420, (pictureH * screen.w) / screen.h));
  const placeName = $derived(ANCHORS.find(([a]) => a === anchor)?.[1] ?? 'Centre');

  const pct = (v: number) => `${(v * 100).toFixed(3)}%`;

  let group = $state<HTMLDivElement | null>(null);
  function arrows(e: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = WAYS.findIndex((w) => w.id === fit);
    const next = WAYS[(at + step + WAYS.length) % WAYS.length]!;
    onfit(next.id);
    group?.querySelector<HTMLElement>(`[data-fit="${next.id}"]`)?.focus();
  }
</script>

<div class="grid gap-2" data-screen-fit={same ? 'same' : fit}>
  <span id="{uid}-label" class="font-medium">On a wider or taller screen</span>
  {#if same}
    <p class="text-muted-foreground">Your overlay matches this screen.</p>
  {:else}
    <div class="flex flex-wrap items-start gap-x-6 gap-y-4">
      <div class="grid max-w-full justify-items-start gap-2">
        <div class="sf-screen bg-muted/40 relative max-w-full overflow-hidden rounded-sm border" style:width="{pictureW}px" style:aspect-ratio="{screen.w} / {screen.h}">
          {#if fit === 'keep'}
            <div class="border-primary/60 bg-primary/10 absolute border border-dashed" style:left={pct(picture.block[0])} style:top={pct(picture.block[1])} style:width={pct(picture.block[2])} style:height={pct(picture.block[3])} aria-hidden="true"></div>
          {/if}
          {#each picture.parts as r, i (i)}
            <div class="bg-primary/50 absolute rounded-[2px]" style:left={pct(r[0])} style:top={pct(r[1])} style:width={pct(r[2])} style:height={pct(r[3])} aria-hidden="true"></div>
          {/each}
          {#if fit === 'keep'}
            <div class="absolute inset-0 grid grid-cols-3 grid-rows-3" role="group" aria-label="Where the block sits">
              {#each ANCHORS as [a, name] (a)}
                <button
                  type="button"
                  class="group sf-place focus-visible:ring-foreground/70 grid cursor-pointer place-items-center outline-none focus-visible:ring-2 focus-visible:ring-inset"
                  aria-label={name}
                  title={name}
                  aria-pressed={anchor === a}
                  onclick={() => anchor !== a && onanchor(a)}
                ><span class="border-muted-foreground/70 group-aria-pressed:border-primary group-aria-pressed:bg-primary size-2.5 rounded-full border" aria-hidden="true"></span></button>
              {/each}
            </div>
          {/if}
        </div>
        <p class="text-muted-foreground" aria-live="polite">{fit === 'keep' ? `Position: ${placeName.toLowerCase()}` : 'Each panel goes to its nearest edges.'}</p>
      </div>
      <!-- svelte-ignore a11y_interactive_supports_focus -->
      <div bind:this={group} class="grid max-w-[24rem] min-w-0 flex-1 basis-64 gap-1" role="radiogroup" aria-labelledby="{uid}-label" tabindex="-1" onkeydown={arrows}>
        {#each WAYS as w (w.id)}
          <button
            type="button"
            role="radio"
            data-fit={w.id}
            aria-checked={fit === w.id}
            tabindex={fit === w.id ? 0 : -1}
            class="group sf-way hover:bg-muted/60 focus-visible:ring-foreground/60 grid cursor-pointer grid-cols-[1rem_minmax(0,1fr)] items-start gap-x-3 gap-y-0.5 rounded-md p-2 text-left outline-none focus-visible:ring-2"
            onclick={() => fit !== w.id && onfit(w.id)}
          >
            <span class="border-muted-foreground/70 group-aria-checked:border-primary mt-0.5 grid size-4 place-items-center rounded-full border" aria-hidden="true"><span class="bg-primary size-2 rounded-full opacity-0 group-aria-checked:opacity-100"></span></span>
            <span class="font-medium">{w.label}</span>
            <span class="text-muted-foreground col-start-2">{w.hint}</span>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .sf-place,
  .sf-way {
    transition: background-color 120ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .sf-place:hover {
    background-color: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    .sf-place,
    .sf-way {
      transition: none;
    }
  }
</style>
