<script lang="ts">
  /**
   * `party` and `fleet`: the members of the player's room (lib/designer/team.ts), in the order the
   * relay client gives. What does not fit is counted in a last line. A party may leave your own row
   * out (`hide_me`). No key here: an overlay lets
   * clicks through, and leaving a room stays in the app.
   */
  import type { FleetEl, PartyEl } from '@/lib/designer/panel';
  import { TEAM_LABEL, countText, emptyText, fleetRows, listedRows, partyRows, teamFit, type TeamFeed } from '@/lib/designer/team';
  import TeamHead from './TeamHead.svelte';
  import TeamMember from './TeamMember.svelte';
  import '../team.css';

  let { el, feed, now, labelPx = 14, wide = 1 }: { el: PartyEl | FleetEl; feed: TeamFeed; now: number; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const fleet = $derived(el.kind === 'fleet');
  const size = $derived(el.size ?? 'full');
  const aged = $derived(Math.max(0, Math.floor((now - feed.at) / 1000)));
  const all = $derived(fleet ? fleetRows(feed.team, aged, size) : partyRows(feed.team, aged));
  /** "Leave me out of the list": the rows listed; the head still counts everyone in the room. */
  const rows = $derived(listedRows(el, all));
  const empty = $derived(emptyText(el.kind, feed, rows.length));

  const px = $derived(Math.max(11, labelPx));
  const em = $derived(w / (px * wide));
  /** Values under the name: no room beside it. */
  const narrow = $derived(w > 0 && em < (size === 'compact' ? 20 : 24));
  const tight = $derived(w > 0 && em < 34);
  /** INCAPACITATED, with its icon and time, beside a name or under it. */
  const long = $derived(w === 0 || em >= (size === 'full' ? (narrow ? 19 : 29) : 34));
  const bars = $derived(w === 0 || em >= (narrow ? 16 : 21));
  // The heights ../team.css gives them.
  const chip = $derived(px * wide * 9.6);
  const cols = $derived(size === 'strip' ? Math.max(1, Math.floor((w + 6) / (chip + 6))) : 1);
  const rowH = $derived(size === 'strip' ? px * 4.1 + 10 : size === 'compact' ? (narrow ? px * 2.7 : px * 1.5) + 8 : (narrow ? px * 5.2 : px * 2.7) + (fleet ? px * 1.2 : 0) + 10);
  const fit = $derived(teamFit({ h, rowH, n: rows.length, max: el.max, cols, lineH: px * 1.4, gap: 4 }));
</script>

{#if !(empty && el.hide_empty)}
  <div class="cp-team" style:--tm="{px}px" style:--tm-row="{rowH}px">
    <TeamHead label={el.label ?? TEAM_LABEL[el.kind]} count={empty ? '' : fleet ? String(rows.length) : countText(feed.team, all.length)} {feed} />
    <div class="cp-tm-list" bind:clientWidth={w} bind:clientHeight={h}>
      {#if empty}
        <p class="cp-tm-empty">{empty}</p>
      {:else}
        <ul data-size={size} data-one={cols === 1 || undefined} style:--tm-cols={cols} aria-label={fleet ? 'Fleet' : 'Party'}>
          {#each rows.slice(0, fit.shown) as row (row.key)}<TeamMember {row} {size} {fleet} {narrow} {tight} {long} {bars} />{/each}
          {#if fit.more}<li class="cp-tm-more">+{fit.more}{#if size === 'strip'}<span class="cp-sr">{' '}more</span>{:else}{' '}more{/if}</li>{/if}
        </ul>
      {/if}
    </div>
  </div>
{/if}
