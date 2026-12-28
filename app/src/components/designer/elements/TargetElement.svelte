<script lang="ts">
  /** `target`: what someone in the room called, its status in a word, who and how long ago. */
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import type { TargetEl } from '@/lib/designer/panel';
  import { TEAM_LABEL, emptyText, targetView, teamHidden, type TeamFeed } from '@/lib/designer/team';
  import { textWidth } from '@/lib/designer/fit';
  import TeamHead from './TeamHead.svelte';
  import '../team.css';

  let { el, feed, now, labelPx = 14, valuePx = 18, wide = 1 }: { el: TargetEl; feed: TeamFeed; now: number; labelPx?: number; valuePx?: number; wide?: number } = $props();
  let w = $state(0);
  const t = $derived(targetView(feed.team, Math.max(0, Math.floor((now - feed.at) / 1000))));
  const empty = $derived(emptyText('target', feed, t ? 1 : 0));
  const px = $derived(Math.max(11, labelPx));
  /** The status under the id: no room beside it. */
  const narrow = $derived(w > 0 && w / (px * wide) < 20);
  /** The id shrinks to its line, to the label's size; then it is cut. */
  const idPx = $derived(t && w > 0 ? Math.max(px, Math.min(valuePx, (w - valuePx * 1.6 - (t.status && !narrow ? textWidth(t.status.length + 3, px, true) * wide : 0) - 24) / (textWidth(t.id.length, 1) * wide * 1.06))) : valuePx);
</script>

{#if !teamHidden('target', feed, empty, { hide_empty: el.hide_empty })}
  <div class="cp-team" style:--tm="{px}px">
    <TeamHead label={el.label ?? TEAM_LABEL.target} {feed} />
    <div class="cp-tm-list" bind:clientWidth={w}>
      {#if empty || !t}
        <p class="cp-tm-empty">{empty}</p>
      {:else}
        <div class="cp-tm-target" data-hostile={t.hostile || undefined} data-narrow={narrow || undefined}>
          <span class="cp-tm-cross" style:font-size="{valuePx * 1.3}px" aria-hidden="true"><Crosshair /></span>
          <span class="cp-tm-tid" style:font-size="{idPx}px">{t.id}</span>
          {#if t.status}<span class="cp-tm-status">{t.status}</span>{/if}
          <span class="cp-tm-by">{t.by}</span>
        </div>
      {/if}
    </div>
  </div>
{/if}
