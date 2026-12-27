<script lang="ts">
  /**
   * One teammate in the three sizes of one design: two lines (`full`), one line (`compact`), a chip
   * (`strip`). `fleet` rows are about the ship: they add the place, and in `full` the fuels.
   * Drawn as text nodes; the whole row is said once, in words.
   */
  import Activity from '@lucide/svelte/icons/activity';
  import LifeBuoy from '@lucide/svelte/icons/life-buoy';
  import Skull from '@lucide/svelte/icons/skull';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { TeamSize } from '@/lib/designer/panel';
  import type { TeamRow } from '@/lib/designer/team';
  import TeamBar from './TeamBar.svelte';
  import TeamLamp from './TeamLamp.svelte';
  import TeamStar from './TeamStar.svelte';

  let { row, size, fleet = false, narrow = false, tight = false, long = true, bars = true, tick = false }: { row: TeamRow; size: TeamSize; fleet?: boolean; /** A tick in the colour of the member's squad (strip and fleet; the party's headings carry it otherwise). */ tick?: boolean; /** No room beside the name: the values go under it. */ narrow?: boolean; /** No room for the ship and the long words. */ tight?: boolean; /** Room for the longest life word. */ long?: boolean; /** Room for bars in a compact row; the numbers always stay. */ bars?: boolean } = $props();
  const place = $derived(fleet && row.place ? row.place : '');
  /** One line has no room for words beside a bar: nothing known is said once. */
  const bare = $derived(size !== 'full' && row.values.length > 0 && row.values.every((v) => v.level === null) ? (row.values.some((v) => v.text === 'not shared') ? 'Not shared' : 'No data') : '');
  const Icon = $derived(row.life?.state === 'dead' ? Skull : row.life?.state === 'downed' ? Activity : TriangleAlert);
</script>

<li class="cp-tm" data-size={size} data-me={row.me || undefined} data-narrow={narrow || undefined} data-nobars={(size === 'compact' && !bars) || undefined} data-said={!!(row.life || row.note || bare) || undefined} data-life={row.life?.state} data-fresh={row.life?.fresh || undefined} data-fleet={fleet || undefined}>
  <span class="cp-sr">{row.say}{place ? `, ${place}` : ''}{fleet && row.fuel.length ? `, fuel: ${row.fuel.map((f) => f.replace('HYD', 'hydrogen').replace('QT', 'quantum')).join(', ')}` : ''}</span>
  <span class="cp-tm-in" aria-hidden="true">
    <TeamLamp shape={row.lamp} />
    <span class="cp-tm-id">
      <span class="cp-tm-name">{#if tick && row.squad}<span class="cp-tm-sqt" style:--sq={row.squad.colour}></span>{/if}<b>{row.name}</b>{#if row.host}<TeamStar />{/if}{#if row.me && size !== 'strip' && bars}<i>YOU</i>{/if}{#if row.help}<LifeBuoy class="cp-tm-call" />{/if}</span>
      {#if size === 'full' && (row.sub || place)}<span class="cp-tm-sub">{row.sub}{row.sub && place ? ' · ' : ''}{place}</span>
      {:else if size === 'compact' && !tight && row.sub}<span class="cp-tm-sub">{row.sub}{place ? ` · ${place}` : ''}</span>{/if}
    </span>
    {#if row.life}
      <span class="cp-tm-life">
        {#if size === 'full'}<Icon />{/if}
        <strong>{size !== 'strip' && long ? row.life.word : row.life.short}</strong>
        <span class="cp-tm-time">{row.life.time}</span>
      </span>
    {:else if row.note || bare}
      <span class="cp-tm-note">{row.note ?? bare}</span>
    {:else}
      <span class="cp-tm-values">
        {#each row.values as v (v.id)}<TeamBar {v} label={size === 'full' ? 'full' : size === 'compact' ? 'short' : 'none'} />{/each}
        {#if fleet && size === 'full' && row.fuel.length}<span class="cp-tm-fuel">{#each row.fuel as f (f)}<span>{f}</span>{/each}</span>{/if}
      </span>
    {/if}
  </span>
</li>
