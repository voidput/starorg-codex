<script lang="ts">
  /**
   * The game overlay page's root (docs/plans/specs/game-overlay.md): the parts the app says show, at
   * the places it worked out, over the running game. View only and silent: buttons are state lamps,
   * Need help has no key, and there is no sound code here. This window is on the player's own
   * screen, so the team parts draw the teammates (`relay_team`, only while such a part is on the
   * design; made-up ones in a Preview).
   *
   * It draws on a message, when a card runs out, when the app goes quiet, and once a second while a
   * team part is on. Nothing else runs: it costs the game a frame only when something changed.
   *
   * Arrange on screen (`arrange`): the overlay gives way to ArrangeLayer.svelte, loaded only then. Its
   * own layer is not drawn at all meanwhile and holds no team feed (`showsLive`).
   */
  import { onDestroy } from 'svelte';
  import DesignOverlayView from '@/components/designer/DesignOverlayView.svelte';
  import { EMPTY_GAME_OVERLAY, gameOverlayPage, holdsTeam, nextLook, placedParts, showsLive } from '@/lib/designer/gameOverlayPage';
  import { QUIET_MS } from '@/lib/designer/streamValues';
  import { SAMPLE_TEAM, type TeamFeed } from '@/lib/designer/team';
  import { getTransport } from '@/lib/contract/client';
  import { gameOverlayApi } from '@/lib/contract/gameOverlay';
  import { addCard, liveCards, type Card } from '@/lib/overlay/cards';
  import { team } from '@/lib/stores/team.svelte';

  let view = $state.raw(EMPTY_GAME_OVERLAY);
  let cards = $state.raw<readonly Card[]>([]);
  let now = $state(Date.now());
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The clock goes on, and the next look is set for when something runs out by itself. */
  function look() {
    now = Date.now();
    if (cards.length) cards = liveCards(cards, now);
    clearTimeout(timer);
    const wait = view.design ? nextLook(view.at, cards, now) : null;
    if (wait !== null) timer = setTimeout(look, wait);
  }
  const take = gameOverlayPage((v) => (view = v), Date.now, (a) => (cards = addCard(liveCards(cards, Date.now()), a, Date.now())));
  function hear(message: unknown) {
    take(message);
    if (!view.design || !showsLive(view)) cards = [];
    look();
  }

  let off: (() => void) | undefined;
  let ended = false;
  async function listen() {
    const stop = await (await getTransport()).onGameOverlayPage(hear);
    if (ended) return stop();
    off = stop;
    // Only now: nothing the app sends is lost.
    await gameOverlayApi.ready();
  }
  void listen().catch((e: unknown) => console.error('the game overlay cannot listen:', e));
  onDestroy(() => {
    ended = true;
    off?.();
    clearTimeout(timer);
  });

  const teamed = $derived(holdsTeam(view));
  const madeUp = $derived(view.link === 'sample');
  $effect(() => {
    if (teamed) return team.hold();
  });
  const made: TeamFeed = { state: 'ok', team: SAMPLE_TEAM, at: 0 };

  // Loaded only to arrange. When it does not load there is no beat, and the host ends it by itself.
  const arranging = $derived(!!view.arrange);
  const live = $derived(showsLive(view));
  let Layer = $state.raw<typeof import('@/components/designer/ArrangeLayer.svelte').default | null>(null);
  $effect(() => {
    if (!arranging || Layer) return;
    import('@/components/designer/ArrangeLayer.svelte').then((m) => (Layer = m.default), (e: unknown) => console.error('arranging cannot start:', e));
  });
</script>

<!-- While arranging nothing of it is drawn, not even a part still on its way out. -->
<div class="gov" data-live hidden={!live} style:opacity={view.place?.opacity ?? 1}>
  <DesignOverlayView
    {view}
    parts={placedParts(view)}
    {cards}
    now={Math.floor(now / 1000) * 1000}
    stale={now - view.at > QUIET_MS}
    still={still || !live}
    k={view.place?.k ?? 1}
    team={madeUp ? made : team.feed}
    teamNow={madeUp ? 0 : team.now}
    game={madeUp ? 'made_up' : 'live'}
  />
</div>
{#if view.arrange && Layer}
  {#key view.arrange.start}<Layer start={view.arrange.start} idle={view.arrange.idle} refused={view.arrange.refused} />{/key}
{/if}

<style>
  .gov {
    position: fixed;
    inset: 0;
    overflow: hidden;
  }
  .gov[hidden] {
    display: none;
  }
  /* What moves for as long as a state lasts costs a frame of the game each time, so it stands still
     here: the stripes of a key on its way, a new call's blinking edge, and a danger banner's
     three-beat swell (finite now, but nothing over the game moves on its own).
     gameoverlaypage.test.ts knows every endless animation of the panels. */
  :global(.cp-banner::before),
  :global(.cp-key .ab-btn::after),
  :global(.cp-tm::after) {
    animation: none !important;
  }
</style>
