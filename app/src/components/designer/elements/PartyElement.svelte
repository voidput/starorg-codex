<script lang="ts">
  /**
   * `party` and `fleet`: the members of the player's room (lib/designer/team.ts), in the order the
   * relay client gives. What does not fit is counted in a last line. A party may leave your own row
   * out (`hide_me`), and draws its rows under their squads (docs/plans/specs/relay-squads.md): a
   * heading a squad, yours first, the others folded to one line when room is short. No key here: an overlay lets
   * clicks through, and leaving a room stays in the app.
   */
  import type { FleetEl, PartyEl } from '@/lib/designer/panel';
  import { TEAM_LABEL, countText, emptyText, fitGroups, fleetRows, groupLine, listedRows, noSquadText, partyGroups, partyRows, squadCount, squadsOf, squadsWithheld, stripRows, teamFit, teamHidden, type TeamFeed } from '@/lib/designer/team';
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
  const party = $derived(el.kind === 'party' ? el : null);
  /** Under squad headings: a party, not a strip, in a room with squads, the option on. */
  const groups = $derived(party && size !== 'strip' ? partyGroups(all, feed.team, party) : null);
  const rows = $derived(groups ? groups.flatMap((g) => g.rows) : party && size === 'strip' ? stripRows(all, feed.team, party) : listedRows(el, all));
  /** Squad ticks where there are no headings. */
  const ticks = $derived(!groups && squadsOf(feed.team).length > 0);
  /** "My squad only" on a stream (no squads there): nobody, never the whole room. */
  const empty = $derived(party?.my_squad_only && groups && !groups.length && all.length && !squadsWithheld(feed.team) ? noSquadText(feed.team) : emptyText(el.kind, feed, rows.length, party ?? {}));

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
  // A heading is as high as the "+N more" line.
  const gfit = $derived(groups ? fitGroups(groups, { h, headH: px * 1.4 + 6, rowH, lineH: px * 1.4, gap: 4, max: el.max }) : null);
  const count = $derived(empty ? '' : fleet ? String(rows.length) : groups && w / (px * wide) >= 24 ? squadCount(countText(feed.team, all.length), feed.team, all) : countText(feed.team, all.length));
</script>

{#if !teamHidden(el.kind, feed, empty, { hide_empty: el.hide_empty, rows })}
  <div class="cp-team" style:--tm="{px}px" style:--tm-row="{rowH}px">
    <TeamHead label={el.label ?? TEAM_LABEL[el.kind]} {count} {feed} />
    <div class="cp-tm-list" bind:clientWidth={w} bind:clientHeight={h}>
      {#if empty}
        <p class="cp-tm-empty">{empty}</p>
      {:else if gfit}
        <ul data-size={size} data-one aria-label="Party by squad">
          {#each gfit.groups as g (g.group.key)}
            <li class="cp-tm-group" data-folded={g.folded || undefined} data-mine={g.group.mine || undefined} style:--sq={g.group.squad?.colour ?? 'var(--look-muted)'}>
              <span class="cp-tm-sqt" aria-hidden="true"></span>
              {#if g.folded}<span class="cp-tm-gname">{groupLine(g.group)}</span>
              {:else}<span class="cp-tm-gname">{g.group.squad?.name ?? 'No squad'}</span>{#if g.group.squad}<span class="cp-tm-gword">{g.group.squad.word}</span>{/if}{#if g.group.count !== null}<span class="cp-tm-gcount">{g.group.count}</span>{/if}{/if}
            </li>
            {#each g.rows as row (row.key)}<TeamMember {row} {size} {narrow} {tight} {long} {bars} />{/each}
          {/each}
          {#if gfit.more}<li class="cp-tm-more">+{gfit.more} more</li>{/if}
        </ul>
      {:else}
        <ul data-size={size} data-one={cols === 1 || undefined} style:--tm-cols={cols} aria-label={fleet ? 'Fleet' : 'Party'}>
          {#each rows.slice(0, fit.shown) as row (row.key)}<TeamMember {row} {size} {fleet} {narrow} {tight} {long} {bars} tick={ticks} />{/each}
          {#if fit.more}<li class="cp-tm-more">+{fit.more}{#if size === 'strip'}<span class="cp-sr">{' '}more</span>{:else}{' '}more{/if}</li>{/if}
        </ul>
      {/if}
    </div>
  </div>
{/if}
