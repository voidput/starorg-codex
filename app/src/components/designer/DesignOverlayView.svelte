<script lang="ts">
  /**
   * The parts of an overlay design that show (docs/plans/specs/overlay-designer.md), each in its
   * look, coming and going with its effect: the one drawing of the OBS design page
   * (DesignOverlayApp.svelte) and the game overlay (GameOverlayApp.svelte). It reads no stream and
   * keeps no clock. View only: buttons are state lamps and nothing here presses. A part on its way
   * out keeps what it last drew. Both are over a game or on a stream: an empty team part draws
   * nothing (lib/designer/team.ts `teamHidden`).
   */
  import PanelBody from './PanelBody.svelte';
  import OverlayAlertsPart from './OverlayAlertsPart.svelte';
  import { partMotion } from '@/lib/designer/partMotion';
  import { designLook, type DesignPageView, type PagePart } from '@/lib/designer/designOverlay';
  import { overlayScale, partScale } from '@/lib/designer/overlayCanvas';
  import { NO_TEAM, type TeamFeed } from '@/lib/designer/team';
  import { toRuleValues } from '@/lib/designer/values';
  import type { Card } from '@/lib/overlay/cards';

  let {
    view,
    parts,
    cards,
    now,
    stale,
    still,
    k = 1,
    team = NO_TEAM,
    teamNow = undefined,
    game = null,
  }: {
    view: DesignPageView;
    /** What shows, each with its upper left corner in CSS px of this window. */
    parts: readonly { p: PagePart; at: readonly [number, number] }[];
    cards: readonly Card[];
    /** A clock to the second. */
    now: number;
    stale: boolean;
    /** Reduced motion. */
    still: boolean;
    /** How much larger than the design each part is drawn. */
    k?: number;
    team?: TeamFeed;
    teamNow?: number;
    /** Over the game: the overlay (`live`) or its Preview (`made_up`); null on the OBS page (PanelBody.svelte `game`). */
    game?: 'live' | 'made_up' | null;
  } = $props();

  /**
   * The design, kept after it went (`gone`): the parts on their way out still read its size and look
   * as they leave. Without it their effect threw, and a part could stay on screen.
   */
  let last: DesignPageView['design'] = null;
  const d = $derived.by(() => (last = view.design ?? last));
  const look = $derived(d ? designLook(d, view.page, view.maker) : null);
  const rule = $derived(toRuleValues(view.values));
  const quiet = $derived<TeamFeed>({ ...team, quiet: true });
  const shown = $derived(parts.map((x) => ({ ...x, key: `${view.page} ${x.p.id}` })));
</script>

{#if d && look}
  {#each shown as { key, p, at } (key)}
    <div class="dov-at" data-part={p.id} style:left="{at[0]}px" style:top="{at[1]}px" style:width="{p.w * d.w}px" style:height="{p.h * d.h}px" style:transform={k === 1 ? undefined : `scale(${k})`}>
      <div class="dov-part" transition:partMotion|global={{ part: p, w: d.w, h: d.h, still }}>
        {#if p.panel}
          <PanelBody panel={p.panel} {look} values={view.values} {rule} {now} {stale} team={quiet} {teamNow} {game} input="view" scale={overlayScale(d)} own={p.scale ?? 1} nobox={p.bare} />
        {:else}
          <OverlayAlertsPart {cards} {look} {still} scale={partScale(d, p)} fromBottom={p.y + p.h / 2 > 0.5} />
        {/if}
      </div>
    </div>
  {/each}
{/if}

<style>
  .dov-at {
    position: absolute;
    transform-origin: 0 0;
  }
  .dov-part,
  .dov-part > :global(*) {
    width: 100%;
    height: 100%;
  }
</style>
