<script lang="ts">
  /**
   * `party` and `fleet`: the members of the player's room (lib/designer/team.ts), in the order the
   * relay client gives. What does not fit is counted in a last line. No key here: an overlay lets
   * clicks through, and leaving a room stays in the app.
   */
  import type { FleetEl, PartyEl } from '@/lib/designer/panel';
  import { TEAM_LABEL, countText, emptyText, fleetRows, partyRows, teamFit, type TeamFeed } from '@/lib/designer/team';
  import TeamHead from './TeamHead.svelte';
  import TeamMember from './TeamMember.svelte';
  import '../team.css';

  let { el, feed, now, labelPx = 14, wide = 1 }: { el: PartyEl | FleetEl; feed: TeamFeed; now: number; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const fleet = $derived(el.kind === 'fleet');
  const size = $derived(el.size ?? 'full');
  const aged = $derived(Math.max(0, Math.floor((now - feed.at) / 1000)));
  const rows = $derived(fleet ? fleetRows(feed.team, aged, size) : partyRows(feed.team, aged));
  const empty = $derived(emptyText(el.kind, feed, rows.length));

  const px = $derived(Math.max(11, labelPx));
  const em = $derived(w / (px * wide));
  const narrow = $derived(w > 0 && em < 24);
  const tight = $derived(w > 0 && em < 32);
  // The heights ../team.css gives them.
  const chip = $derived(px * wide * 9.6);
  const cols = $derived(size === 'strip' ? Math.max(1, Math.floor((w + 6) / (chip + 6))) : 1);
  const rowH = $derived(size === 'strip' ? px * 4.1 + 10 : size === 'compact' ? px * 1.5 + 8 : narrow ? px * 5.2 + 10 : px * 2.7 + 10);
  const fit = $derived(teamFit({ h, rowH, n: rows.length, max: el.max, cols, lineH: px * 1.4, gap: 4 }));
</script>

{#if !(empty && el.hide_empty)}
  <div class="cp-team" style:--tm="{px}px" style:--tm-row="{rowH}px">
    <TeamHead label={el.label ?? TEAM_LABEL[el.kind]} count={empty ? '' : fleet ? String(rows.length) : countText(feed.team, rows.length)} {feed} />
    <div class="cp-tm-list" bind:clientWidth={w} bind:clientHeight={h}>
      {#if empty}
        <p class="cp-tm-empty">{empty}</p>
      {:else}
        <ul data-size={size} style:--tm-cols={cols} aria-label={fleet ? 'Fleet' : 'Party'}>
          {#each rows.slice(0, fit.shown) as row (row.key)}<TeamMember {row} {size} {fleet} {narrow} {tight} />{/each}
          {#if fit.more}<li class="cp-tm-more">+{fit.more}<span class={size === 'strip' ? 'cp-sr' : undefined}> more</span></li>{/if}
        </ul>
      {/if}
    </div>
  </div>
{/if}
