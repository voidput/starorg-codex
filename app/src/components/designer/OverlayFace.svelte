<script lang="ts">
  /**
   * One page of an overlay design drawn with made-up values, as its Browser Source draws it, scaled
   * to `width` CSS pixels: the parts at their places on the see-through canvas. Used by the editor's
   * canvas, the cards of Designer > Overlays, an assistant's draft, and Arrange on screen over the game
   * (so no Tailwind class here). Inert: nothing presses.
   */
  import PanelBody from './PanelBody.svelte';
  import OverlayAlertsPart from './OverlayAlertsPart.svelte';
  import { designer } from '@/lib/designer/store.svelte';
  import { overlayScale, partName, partScale, type OverlayDesign } from '@/lib/designer/overlayDesigns';
  import { SAMPLE_CARDS, overlayLook, partShows, sampleRules } from '@/lib/designer/overlayUse';
  import { SAMPLE_MAKER, panelFor } from '@/lib/designer/viewer';
  import { withParty } from '@/lib/designer/partOptions';
  import type { Look } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import type { TeamFeed } from '@/lib/designer/team';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let {
    design: d,
    page = 0,
    width,
    sample,
    hidden = 'gone',
    panels = designer.panels,
    looks = designer.looks,
    team = undefined,
  }: {
    design: OverlayDesign;
    page?: number;
    width: number;
    sample: TelemetrySignals | null;
    /** Parts whose rule does not hold: left out, or drawn faintly (the editor). */
    hidden?: 'gone' | 'faint';
    panels?: Readonly<Record<string, { panel: Panel }>>;
    looks?: Readonly<Record<string, Look>>;
    /** Made-up teammates for the team parts; without them those parts are empty. */
    team?: TeamFeed;
  } = $props();

  const fit = $derived(width / d.w);
  const rule = $derived(sampleRules(sample));
  const look = $derived(overlayLook(d, page, looks, SAMPLE_MAKER));
  const parts = $derived((d.pages[page]?.parts ?? []).map((p) => ({ p, on: partShows(p, rule) })).filter((x) => x.on || hidden === 'faint'));
  const panelOf = (ref: string) => panelFor(ref, panels);
  const NOW = 1_767_000_000_000;
</script>

<div class="of-face" inert aria-hidden="true" data-overlay-face style:width="{d.w}px" style:height="{d.h}px" style:transform="scale({fit})">
  {#each parts as { p, on } (p.id)}
    {@const own = p.panel ? panelOf(p.panel) : null}
    {@const panel = own ? withParty(own, p.party) : null}
    <div class="of-part" class:of-off={!on} data-face-part={p.id} style:left="{p.x * 100}%" style:top="{p.y * 100}%" style:width="{p.w * 100}%" style:height="{p.h * 100}%">
      {#if panel}
        <PanelBody {panel} {look} values={sample} {rule} now={NOW} {team} teamNow={team ? 0 : undefined} stale={false} input="view" preview overlay scale={overlayScale(d)} own={p.scale ?? 1} nobox={p.bare} />
      {:else if p.alerts}
        <OverlayAlertsPart cards={SAMPLE_CARDS} {look} still scale={partScale(d, p)} fromBottom={p.y + p.h / 2 > 0.5} />
      {:else}
        <div class="of-missing">{partName(p, panelOf)}: draws nothing</div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .of-face {
    position: relative;
    transform-origin: 0 0;
  }
  .of-part {
    position: absolute;
  }
  .of-part > :global(*) {
    width: 100%;
    height: 100%;
  }
  .of-off {
    opacity: 0.3;
  }
  .of-missing {
    display: grid;
    place-items: center;
    border: 2px dashed #ff5a5f;
    background: rgb(10 14 20 / 0.8);
    color: #ffd7d8;
    font-size: 24px;
    text-align: center;
  }
</style>
