<script lang="ts">
  /**
   * The overlay design page's root (docs/plans/specs/overlay-designer.md): the parts the app says
   * show, each at its place on a see-through canvas of the design's size (the OBS source matches
   * it), in its look, coming and going with its effect. View only: buttons arrive as state lamps and
   * nothing here presses. Which page and which parts show is the app's to say; values come only from
   * the stream, for the parts that show. A part on its way out keeps what it last drew. Alert sounds
   * only where the design's switch is on. Reduced motion is respected.
   */
  import { onDestroy } from 'svelte';
  import PanelBody from '@/components/designer/PanelBody.svelte';
  import OverlayAlertsPart from '@/components/designer/OverlayAlertsPart.svelte';
  import { partMotion } from '@/lib/designer/partMotion';
  import { EMPTY_DESIGN, designLook, designPage, designSlotOf, openDesignStream } from '@/lib/designer/designOverlay';
  import { overlayScale } from '@/lib/designer/overlayDesigns';
  import { QUIET_MS } from '@/lib/designer/panelOverlay';
  import { toRuleValues } from '@/lib/designer/values';
  import { allowSpeech, playSteps, stopAll, unlock } from '@/lib/alertSound';
  import { addCard, liveCards, type Card } from '@/lib/overlay/cards';
  import { overlayPlayer, soundAlert } from '@/lib/overlay/sound';
  import { browserDeps, shouldReload } from '@/lib/overlay/stream';
  import type { AlertData } from '@/lib/overlay/types';

  const slot = designSlotOf(location.pathname);
  let view = $state.raw(EMPTY_DESIGN);
  let cards = $state.raw<readonly Card[]>([]);
  let now = $state(Date.now());
  let firstBuild: string | null = null;
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Never this computer's speech: a spoken alert plays its voice pack line, else its stand-in tone.
  allowSpeech(false);
  const player = overlayPlayer({ play: (steps, severity) => playSteps(steps, severity), stopAll });

  /** The app was updated while OBS ran: this page is an old one. */
  function build(b: string) {
    let storage: Storage | null = null;
    try {
      storage = sessionStorage;
    } catch {
      storage = null;
    }
    if (!import.meta.env.DEV && shouldReload(firstBuild, b, storage)) location.reload();
    firstBuild ??= b;
  }
  function alert(a: AlertData) {
    const t = Date.now();
    cards = addCard(liveCards(cards, t), a, t);
    const heard = view.design?.sound ? soundAlert(a, t) : null;
    if (heard) player.submit([heard]);
  }

  const timer = setInterval(() => {
    now = Date.now();
    if (cards.length) cards = liveCards(cards, now);
  }, 500);
  const stream = slot ? openDesignStream(`/d/${slot}/events`, designPage((v) => (view = v), Date.now, { build, alert }), browserDeps()) : null;
  onDestroy(() => {
    clearInterval(timer);
    player.stop();
    stream?.stop();
  });

  const d = $derived(view.design);
  const page = $derived(d?.pages.find((p) => p.id === view.page) ?? null);
  const shown = $derived((page?.parts ?? []).filter((p) => view.parts.includes(p.id)).map((p) => ({ key: `${view.page} ${p.id}`, p })));
  const look = $derived(d ? designLook(d, view.page, view.maker) : null);
  const rule = $derived(toRuleValues(view.values));
  const stale = $derived(now - view.at > QUIET_MS);
  const sec = $derived(Math.floor(now / 1000) * 1000);
  const sound = $derived(d?.sound ?? false);
  // OBS's browser lets a page start audio by itself; elsewhere it waits for a click.
  $effect(() => {
    if (sound) unlock();
    else player.stop();
  });
</script>

{#if d && look}
  <div class="dov" style:width="{d.w}px" style:height="{d.h}px">
    {#each shown as { key, p } (key)}
      <div class="dov-part" transition:partMotion|global={{ part: p, w: d.w, h: d.h, still }} style:left="{p.x * 100}%" style:top="{p.y * 100}%" style:width="{p.w * 100}%" style:height="{p.h * 100}%">
        {#if p.panel}
          <PanelBody panel={p.panel} {look} values={view.values} {rule} now={sec} {stale} input="view" scale={overlayScale(d)} />
        {:else}
          <OverlayAlertsPart {cards} {look} {still} scale={overlayScale(d)} fromBottom={p.y + p.h / 2 > 0.5} />
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .dov {
    position: absolute;
    left: 0;
    top: 0;
    overflow: hidden;
  }
  .dov-part {
    position: absolute;
  }
  .dov-part > :global(*) {
    width: 100%;
    height: 100%;
  }
</style>
