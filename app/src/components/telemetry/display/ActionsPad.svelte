<script lang="ts">
  /**
   * The Actions page, one component for the PC's telemetry display window and the LAN view's
   * paired page (docs/plans/specs/telemetry-display-window.md, telemetry-lan-view.md,
   * telemetry-interactive-cockpit.md): the game's actions as big stateful touch buttons
   * (ActionButton.svelte), grouped by category like the Live telemetry screen's Actions tab.
   * The list, the states and the presses are the window's controls store
   * (lib/stores/controls.svelte.ts), configured by the window's root with where a press goes:
   * the app's own commands (the display window) or the PC's signed LAN API (a device).
   *
   * - Not ready (game actions off, the game not running; on a device also its own switch): the
   *   reason only, never a button, whether or not the list was read before.
   * - One tap is one press (no hold, no repeat). A pressed button waits for its answer
   *   (`aria-disabled`, focus stays); the others stay usable (the Rust gate, and on a device the
   *   PC's one-in-flight limit, still decide).
   * - Short windows (a 1280x360 panel): the heading is for screen readers only and the intro
   *   line goes, so the buttons get the room.
   * - Dangerous actions (self destruct, eject...): on the PC they show in red, "Asks first", and
   *   ask every time with the window's dialog (PressConfirm.svelte, `dangerConfirm`); a device
   *   never gets them: they show inert, "On the PC only", under "Pressed on the PC only".
   * - Each press shows its word on its button for a moment, and the reason below.
   */
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import { groupActions, humanName } from '@/lib/telemetry';
  import { padReadyText } from '@/lib/actionsPad';
  import { cellsOf } from '@/lib/cockpit/controlSets';
  import { controls } from '@/lib/stores/controls.svelte';

  const uid = $props.id();
  const kind = $derived(controls.kind);
  const ready = $derived(controls.ready);
  const list = $derived(controls.list);

  const groups = $derived(groupActions((list?.actions ?? []).map((a) => ({ ...a, holdable: false }))).map((g) => ({ category: g.category, cells: cellsOf(g.actions.map((a) => a.action_name)) })));
  const pcOnly = $derived(list?.pc_only ?? []);
  const why = $derived(padReadyText(ready, kind));
  // This page's status line speaks each answer (the quick bar's goes quiet meanwhile).
  $effect(() => controls.ownStatus());
  // Poll the control states while the page draws buttons (not while it shows a reason).
  $effect(() => {
    if (ready === 'ready' && !!list && (groups.length > 0 || pcOnly.length > 0)) return controls.hold();
  });
</script>

<section class="ap-pad @container/pad relative grid content-start gap-4 p-4" aria-labelledby="{uid}-title" data-actions-pad={kind}>
  <div class="ap-head grid gap-1">
    <h2 id="{uid}-title" class="ap-title text-[18px] font-semibold">Actions</h2>
    {#if why}
      <p class="bg-warning/15 border-warning/40 rounded-lg border px-3 py-2 text-[15px]" role="status">{why}</p>
    {:else}
      <p class="ap-intro text-muted-foreground text-[14px]">A tap presses the action in your game at once. Each button shows its state now ("?": not yet seen changing in game).{kind === 'local' && list?.confirm.length ? ' Red ones ask first, every time.' : ''}</p>
    {/if}
  </div>

  {#if ready === 'ready'}
    {#if controls.loadError}
      <div class="flex flex-wrap items-center gap-3">
        <p class="text-warning text-[14px]" role="status">{kind === 'local' ? "The game's actions could not be read." : "The PC could not read the game's actions."}</p>
        <button type="button" class="bg-card focus-visible:ring-ring/60 inline-flex h-11 items-center rounded-lg border px-4 text-[15px] font-medium outline-none focus-visible:ring-2" onclick={() => void controls.load()}>Try again</button>
      </div>
    {:else if !list}
      <p class="text-muted-foreground text-[14px]" role="status">Reading the game's actions…</p>
    {:else if groups.length === 0}
      <p class="text-muted-foreground text-[14px]">The game lists its actions once you have spawned.</p>
    {:else}
      {#each groups as g (g.category)}
        <section class="grid gap-2" aria-label={humanName(g.category)}>
          <h3 class="text-muted-foreground text-[13px] font-semibold tracking-wide uppercase">{humanName(g.category)}</h3>
          <div class="grid grid-cols-2 gap-2 @min-[480px]/pad:grid-cols-3 @min-[760px]/pad:grid-cols-4 @min-[1100px]/pad:grid-cols-6">
            {#each g.cells as c (c.kind === 'one' ? c.action : `row:${c.group}`)}
              <ActionButton cell={c} size="pad" showName={c.kind === 'one'} class={c.kind === 'row' ? 'col-span-2' : ''} />
            {/each}
          </div>
        </section>
      {/each}
    {/if}
    {#if pcOnly.length}
      <section class="grid gap-2" aria-label="Pressed on the PC only">
        <h3 class="text-muted-foreground text-[13px] font-semibold tracking-wide uppercase">Pressed on the PC only</h3>
        <div class="grid grid-cols-2 gap-2 @min-[480px]/pad:grid-cols-3 @min-[760px]/pad:grid-cols-4 @min-[1100px]/pad:grid-cols-6">
          {#each pcOnly as a (a)}
            <ActionButton cell={{ kind: 'one', action: a }} size="pad" showName />
          {/each}
        </div>
      </section>
    {/if}
    <p class="min-h-5 text-[14px]" aria-live="polite">
      {#if controls.status}<span class={controls.status.ok ? 'text-success' : 'text-warning'}>{controls.status.text}</span>{/if}
    </p>
  {/if}
</section>

<style>
  /* A short window (the 1280x360 panel; 2560x720 at its zoom is 480 px high): the buttons get
     the room. The heading stays for screen readers. */
  @media (max-height: 520px) {
    .ap-pad {
      gap: 0.5rem;
      padding: 0.25rem 0.5rem 0.5rem;
    }
    .ap-title {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
      white-space: nowrap;
    }
    .ap-intro {
      display: none;
    }
    .ap-head:not(:has(> p[role='status'])) {
      display: none;
    }
    .ap-pad :global(.ab-btn) {
      min-height: 3rem;
    }
  }
</style>
