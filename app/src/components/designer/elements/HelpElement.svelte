<script lang="ts">
  /**
   * `help`: who called for help, where, and how long the call still runs. On a surface that can be
   * pressed it has the key: held for 0.6 s it calls (the place by name goes to the room), and while
   * the own call runs one press takes it back. Nothing goes to the game, and nothing but the
   * user's own press calls.
   */
  import LifeBuoy from '@lucide/svelte/icons/life-buoy';
  import type { HelpEl } from '@/lib/designer/panel';
  import { HELP_HOLD_MS, TEAM_LABEL, emptyText, helpKey, helpRows, teamFit, teamHidden, type HelpHost, type TeamFeed } from '@/lib/designer/team';
  import TeamHead from './TeamHead.svelte';
  import '../team.css';

  let { el, feed, now, host = null, pressable = false, preview = false, labelPx = 14 }: { el: HelpEl; feed: TeamFeed; now: number; host?: HelpHost | null; pressable?: boolean; preview?: boolean; labelPx?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const aged = $derived(Math.max(0, Math.floor((now - feed.at) / 1000)));
  const rows = $derived(helpRows(feed.team, aged));
  const key = $derived(helpKey(feed.team, aged));
  const keyed = $derived(feed.state === 'ok' && (preview || (pressable && !!host)));
  const empty = $derived(emptyText('help', feed, rows.length));
  const px = $derived(Math.max(11, labelPx));
  /** The place under the name: no room beside it. */
  const narrow = $derived(w > 0 && w / px < 20);
  /** The ring goes: the seconds beside it say the same. */
  const tiny = $derived(w > 0 && w / px < 13);
  const rowH = $derived((narrow ? px * 2.7 : px * 1.5) + 8);
  const fit = $derived(teamFit({ h, rowH, n: rows.length, max: el.max, lineH: px * 1.4, gap: 4 }));

  let holding = $state(false);
  let refused = $state('');
  let busy = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(timer));

  async function send(on: boolean) {
    release();
    if (busy || !host || !pressable || preview) return;
    busy = true;
    refused = (await host.call(on)) ?? '';
    busy = false;
  }
  function press() {
    if (holding || key.state === 'off') return;
    refused = '';
    if (key.state === 'calling') return void send(false);
    holding = true;
    timer = setTimeout(() => void send(true), HELP_HOLD_MS);
  }
  function release() {
    holding = false;
    clearTimeout(timer);
  }
  const isKey = (e: KeyboardEvent) => e.key === 'Enter' || e.key === ' ';
</script>

{#if !teamHidden('help', feed, empty, { hide_empty: el.hide_empty, keyed })}
  <div class="cp-team" style:--tm="{px}px" style:--tm-row="{rowH}px" data-keyed={keyed || undefined}>
    <TeamHead label={el.label ?? TEAM_LABEL.help} count={rows.length ? String(rows.length) : ''} {feed} />
    <div class="cp-tm-list" bind:clientWidth={w} bind:clientHeight={h}>
      {#if empty}
        <p class="cp-tm-empty">{empty}</p>
      {:else}
        <ul data-size="compact" aria-label="Calls for help">
          {#each rows.slice(0, fit.shown) as r (r.key)}
            <li class="cp-tm" data-size="help" data-narrow={narrow || undefined} data-tiny={tiny || undefined}>
              <span class="cp-tm-in">
                <LifeBuoy class="cp-tm-call" aria-hidden="true" />
                <span class="cp-tm-id"><span class="cp-tm-name"><b>{r.name}</b>{#if r.me}<i>YOU</i>{/if}</span><span class="cp-tm-sub">{r.place}</span></span>
                <span class="cp-tm-time"><span class="cp-sr">runs for another </span>{r.left}</span>
                <svg class="cp-tm-ring" viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="6" /><circle class="cp-tm-ring-on" cx="8" cy="8" r="6" pathLength="100" stroke-dasharray="{(r.share * 100).toFixed(1)} 100" transform="rotate(-90 8 8)" /></svg>
              </span>
            </li>
          {/each}
          {#if fit.more}<li class="cp-tm-more">+{fit.more} more</li>{/if}
        </ul>
      {/if}
    </div>
    {#if keyed}
      {#snippet face()}<LifeBuoy aria-hidden="true" /><span class="cp-tm-key-words"><b>{key.label}</b><span>{refused || key.sub}</span></span>{/snippet}
      {#if preview}
        <span class="cp-tm-key" data-state={key.state}>{@render face()}</span>
      {:else}
        <button
          type="button"
          class="cp-tm-key"
          data-state={key.state}
          data-holding={holding || undefined}
          aria-disabled={key.state === 'off' ? 'true' : undefined}
          onpointerdown={(e) => e.button === 0 && press()}
          onpointerup={release}
          onpointerleave={release}
          onpointercancel={release}
          oncontextmenu={(e) => e.preventDefault()}
          onkeydown={(e) => {
            if (!isKey(e)) return;
            e.preventDefault();
            if (!e.repeat) press();
          }}
          onkeyup={(e) => {
            if (!isKey(e)) return;
            e.preventDefault();
            release();
          }}
          onblur={release}
          onclick={(e) => {
            // Only a screen reader's own activation arrives as a click of no pointer and no key: it cannot hold.
            if (e.detail === 0 && key.state !== 'off') void send(key.state !== 'calling');
          }}
        >
          {@render face()}
        </button>
        <span class="cp-sr" role="status">{refused}</span>
      {/if}
    {/if}
  </div>
{/if}
