<script lang="ts">
  /**
   * `squad`: the player's own squad in the room (docs/plans/specs/relay-squads.md): its name and
   * type, who it reports to, its lead, members up and down. The type is a word and a tick in the
   * look's colour for it. No counts while the room has more than the client hands on. No key here.
   */
  import type { SquadEl } from '@/lib/designer/panel';
  import { TEAM_LABEL, emptyText, mySquadView, teamHidden, type TeamFeed } from '@/lib/designer/team';
  import TeamHead from './TeamHead.svelte';
  import '../team.css';

  let { el, feed, labelPx = 14 }: { el: SquadEl; feed: TeamFeed; labelPx?: number } = $props();
  const v = $derived(mySquadView(feed.team));
  const empty = $derived(emptyText('squad', feed, v ? 1 : 0));
  const px = $derived(Math.max(11, labelPx));
  const sub = $derived(v ? [v.squad.parent ? `reports to ${v.squad.parent}` : 'top level', v.lead ? `lead ${v.lead}` : ''].filter(Boolean).join(' · ') : '');
</script>

{#if !teamHidden('squad', feed, empty, { hide_empty: el.hide_empty })}
  <div class="cp-team" style:--tm="{px}px">
    <TeamHead label={el.label ?? TEAM_LABEL.squad} {feed} />
    <div class="cp-tm-list">
      {#if empty || !v}
        <p class="cp-tm-empty">{empty}</p>
      {:else}
        <div class="cp-tm-squad" style:--sq={v.squad.colour}>
          <span class="cp-sr">{v.squad.name}, {v.squad.word} squad, {sub}{#if v.up !== null && v.down !== null}, {v.up} up, {v.down} down{/if}</span>
          <span class="cp-tm-squad-name" aria-hidden="true"><span class="cp-tm-sqt"></span><b>{v.squad.name}</b><span class="cp-tm-gword">{v.squad.word}</span></span>
          <span class="cp-tm-squad-sub" aria-hidden="true">{sub}</span>
          {#if v.up !== null && v.down !== null}<span class="cp-tm-squad-counts" aria-hidden="true"><span>{v.up} UP</span><span data-down={v.down > 0 || undefined}>{v.down} DOWN</span></span>{/if}
        </div>
      {/if}
    </div>
  </div>
{/if}
