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
   * - A dense pad for a wide, short strip (`padGroups`): groups flow side by side, each its label
   *   over its buttons, every button one cell of the same size. On foot the on-foot block
   *   (FootPad) leads; big groups (the emotes) start folded behind one button; groups where
   *   nothing works now (the ship's lights on foot: N/A or not listed) fold into one muted line
   *   at the end. In the Emotes group a button reads "At ease", not "Emote: At ease". Scrolling,
   *   where still needed, is vertical; a tap that does not move always presses.
   */
  import { tick } from 'svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ActionButton from '@/components/telemetry/controls/ActionButton.svelte';
  import FootPad from '@/components/telemetry/controls/FootPad.svelte';
  import { emoteWord, humanName } from '@/lib/telemetry';
  import { padGroups, padReadyText } from '@/lib/actionsPad';
  import { cellsOf } from '@/lib/cockpit/controlSets';
  import { controls } from '@/lib/stores/controls.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';

  const uid = $props.id();
  const kind = $derived(controls.kind);
  const ready = $derived(controls.ready);
  const list = $derived(controls.list);

  /** On foot (the frame has no ship): the on-foot block leads. */
  const onFoot = $derived(!!telemetry.frame && !telemetry.frame.snapshot.ship);
  /** Nothing in it works now: the game says N/A (NO SHIP on foot) or does not list it. */
  const unavailable = (a: string) => {
    const v = controls.view(a);
    return v.tone === 'na' || v.inert === 'unlisted';
  };
  const groups = $derived(padGroups(list?.actions ?? [], { onFoot, unavailable }).map((g) => ({ ...g, cells: cellsOf(g.actions) })));
  const pcOnly = $derived(list?.pc_only ?? []);
  const why = $derived(padReadyText(ready, kind));
  /** Folded groups opened by the player (the big ones and the "not now" line). */
  let open = $state<Record<string, boolean>>({});
  const offGroups = $derived(groups.filter((g) => g.kind === 'off'));
  /** A set row's cells: one per segment, two to four (NAV / SCM two, the four operator modes
   *  four), so no word breaks inside a segment. */
  const rowSpan = (c: { kind: string; actions?: readonly string[] }) => (c.kind === 'row' ? Math.min(4, Math.max(2, c.actions?.length ?? 2)) : 1);
  const SPAN = { 1: '', 2: 'col-span-2', 3: 'col-span-3', 4: 'col-span-4' } as Record<number, string>;
  const width = (cells: { kind: string; actions?: readonly string[] }[]) => cells.reduce((n, c) => n + rowSpan(c), 0);
  /** Open or fold a big group; focus moves to the button that takes the toggle's place (the
   *  element changes), never to the page. */
  async function fold(id: string, to: boolean) {
    open = { ...open, [id]: to };
    await tick();
    document.getElementById(`${uid}-fold-${id}`)?.focus();
  }
  /** A group's heading; on foot the on-foot block is "On foot", so the rest of that category reads
   *  "More on foot" (never two groups of one name). */
  const groupName = (id: string) => {
    const n = humanName(id);
    return n === 'On foot' && groups.some((g) => g.id === 'foot') ? 'More on foot' : n;
  };
  // This page's status line speaks each answer (the quick bar's goes quiet meanwhile).
  $effect(() => controls.ownStatus());
  // Poll the control states while the page draws buttons (not while it shows a reason).
  $effect(() => {
    if (ready === 'ready' && !!list && (groups.length > 0 || pcOnly.length > 0)) return controls.hold();
  });
</script>

<section class="ap-pad @container/pad relative grid grid-cols-[minmax(0,1fr)] content-start gap-4 p-4" aria-labelledby="{uid}-title" data-actions-pad={kind}>
  <div class="ap-head grid gap-1">
    <h2 id="{uid}-title" class="ap-title text-[18px] font-semibold">Actions</h2>
    {#if why}
      <p class="bg-warning/15 border-warning/40 rounded-lg border px-3 py-2 text-[15px]" role="status">{why}</p>
    {:else}
      <p class="ap-intro text-muted-foreground text-[14px]">A tap presses the action in your game at once. Each button shows its state where the game reports it.{kind === 'local' && list?.confirm.length ? ' Red ones ask first, every time.' : ''}</p>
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
      <!-- Groups flow side by side, each its label over its buttons; every button one cell of the
           same size (a set row two). -->
      <div class="ap-flow flex flex-wrap items-start gap-x-6 gap-y-3">
        {#each groups.filter((g) => g.kind !== 'off') as g (g.id)}
          {#if g.id === 'foot'}
            <!-- As wide as its lenses (at most six across), so the next groups sit beside it. -->
            <FootPad label="On foot" size="pad" class="ap-foot" style="--ap-cols: {g.actions.length}" />
          {:else if g.kind === 'big' && !open[g.id]}
            <section class="ap-group grid gap-1.5" aria-label={humanName(g.id)} style="--ap-cols: 2">
              <h3 class="ap-label text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">{humanName(g.id)}</h3>
              <div class="ap-cells grid gap-2">
                <button type="button" id="{uid}-fold-{g.id}" class="ap-fold bg-card focus-visible:ring-ring/60 col-span-2 inline-flex items-center justify-between gap-2 rounded-xl border px-3 text-[15px] font-medium outline-none focus-visible:ring-2" aria-expanded="false" onclick={() => void fold(g.id, true)}>
                  <span>{humanName(g.id)} <span class="text-muted-foreground">· {g.actions.length}</span></span><ChevronDown class="size-5" aria-hidden="true" />
                </button>
              </div>
            </section>
          {:else}
            <section class="ap-group grid gap-1.5" aria-label={groupName(g.id)} style="--ap-cols: {width(g.cells)}">
              <div class="ap-labelrow flex items-center gap-2">
                <h3 class="ap-label text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">{groupName(g.id)}</h3>
                {#if g.kind === 'big'}<button type="button" id="{uid}-fold-{g.id}" class="text-muted-foreground focus-visible:ring-ring/60 ml-auto inline-flex h-11 items-center rounded-lg border px-3 text-[13px] outline-none focus-visible:ring-2" aria-expanded="true" onclick={() => void fold(g.id, false)}>Fold</button>{/if}
              </div>
              <div class="ap-cells grid gap-2">
                {#each g.cells as c (c.kind === 'one' ? c.action : `row:${c.group}`)}
                  <ActionButton cell={c} size="pad" showName={c.kind === 'one' && g.id !== 'player_emotes'} text={c.kind === 'one' && g.id === 'player_emotes' ? emoteWord(c.action) : null} class={SPAN[rowSpan(c)]} />
                {/each}
              </div>
            </section>
          {/if}
        {/each}
      </div>
      {#if offGroups.length}
        <!-- What cannot work here now (the ship's lights on foot): one muted line, opened on demand. -->
        <div class="ap-off grid gap-2">
          <button type="button" class="text-muted-foreground focus-visible:ring-ring/60 inline-flex min-h-11 items-center gap-2 justify-self-start rounded-lg border border-dashed px-3 text-left text-[13px] outline-none focus-visible:ring-2" aria-expanded={!!open.__off} onclick={() => (open = { ...open, __off: !open.__off })}>
            <span>Not available now: {offGroups.map((g) => humanName(g.id)).join(', ')}</span><ChevronDown class={['size-4 shrink-0', open.__off && 'rotate-180']} aria-hidden="true" />
          </button>
          {#if open.__off}
            <div class="ap-flow flex flex-wrap items-start gap-x-6 gap-y-3">
              {#each offGroups as g (g.id)}
                <section class="ap-group grid gap-1.5" aria-label={humanName(g.id)} style="--ap-cols: {width(g.cells)}">
                  <h3 class="ap-label text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">{humanName(g.id)}</h3>
                  <div class="ap-cells grid gap-2">
                    {#each g.cells as c (c.kind === 'one' ? c.action : `row:${c.group}`)}
                      <ActionButton cell={c} size="pad" showName={c.kind === 'one'} class={SPAN[rowSpan(c)]} />
                    {/each}
                  </div>
                </section>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    {/if}
    {#if pcOnly.length}
      <section class="ap-group grid gap-1.5" aria-label="Pressed on the PC only" style="--ap-cols: {pcOnly.length}">
        <h3 class="ap-label text-muted-foreground text-[12px] font-semibold tracking-wide uppercase">Pressed on the PC only</h3>
        <div class="ap-cells grid gap-2">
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
  /* One cell for every button on the page, the same width and height (a set row two to four
     cells wide, its segments on the columns), so the buttons of every group sit on one grid. A
     group is as wide as its buttons, at most as many across as the page holds (`--ap-max`: six,
     up to ten on the wide strip), so small groups sit side by side and the strip's width is used. */
  .ap-pad {
    --ap-cell: 10rem;
    --ap-row: 4rem;
    --ap-max: 6;
  }
  /* Between a phone and the wide strip (a phone lying down, a tablet) the cell shrinks with the
     page, to 8.5rem, so six fill a row and small groups still sit side by side instead of each
     taking a row and leaving the right side empty. cqi is the pad's own width (its children's
     container). */
  .ap-pad > :global(*) {
    --ap-cell: clamp(8.5rem, calc((100cqi - 2rem - 2.5rem) / 6), 10rem);
  }
  /* A wider pad takes more across: n cells (the cell may give up to half a rem so n fit), 0.5rem
     gaps, in the pad's content box. */
  @container pad (min-width: 1112px) {
    .ap-pad > :global(*) {
      --ap-max: 7;
      --ap-cell: min(10rem, calc((100cqi - 3rem) / 7));
    }
  }
  @container pad (min-width: 1272px) {
    .ap-pad > :global(*) {
      --ap-max: 8;
      --ap-cell: min(10rem, calc((100cqi - 3.5rem) / 8));
    }
  }
  @container pad (min-width: 1432px) {
    .ap-pad > :global(*) {
      --ap-max: 9;
      --ap-cell: min(10rem, calc((100cqi - 4rem) / 9));
    }
  }
  @container pad (min-width: 1592px) {
    .ap-pad > :global(*) {
      --ap-max: 10;
      --ap-cell: min(10rem, calc((100cqi - 4.5rem) / 10));
    }
  }
  /* As wide as its buttons, never wider than the page: a group too wide for a phone lying down
     wraps its buttons instead of running off the side. */
  .ap-pad :global(.ap-group) {
    width: min(100%, calc(min(var(--ap-cols, 4), var(--ap-max)) * var(--ap-cell) + (min(var(--ap-cols, 4), var(--ap-max)) - 1) * 0.5rem));
  }
  .ap-pad :global(.ap-cells) {
    grid-template-columns: repeat(auto-fill, var(--ap-cell));
    grid-auto-rows: var(--ap-row);
    align-items: stretch;
  }
  /* Every button fills its cell; its words stay inside (two lines of label at most). */
  .ap-pad :global(.ap-cells > *) {
    min-height: 0;
    height: 100%;
  }
  .ap-pad :global(.ap-cells .ab-btn) {
    min-height: 0;
    overflow: hidden;
  }
  .ap-pad :global(.ap-cells .ab-text > span:not(.sr-only)) {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  /* A set row: its state is the group's (the lit segment, and the row's name for screen
     readers), so no caption line above it here; its segments sit on the page's columns. */
  .ap-pad :global(.ap-cells .ab-row) {
    grid-template-rows: minmax(0, 1fr);
  }
  .ap-pad :global(.ap-cells .ab-row > .ab-caption) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
  .ap-pad :global(.ap-cells .ab-row > .ab-segs) {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }
  /* A narrow page (a phone): every group full width, two or three buttons across. */
  @container pad (max-width: 640px) {
    .ap-pad :global(.ap-group) {
      width: 100%;
    }
    .ap-pad :global(.ap-cells) {
      grid-template-columns: repeat(auto-fill, minmax(8rem, 1fr));
    }
    /* A set row takes the whole line (never more columns than the phone has). */
    .ap-pad :global(.ap-cells > .ab-row) {
      grid-column: 1 / -1;
    }
  }
  /* A short window (the 1280x360 panel; 2560x720 at its zoom is 480 px high): the buttons get
     the room. The heading stays for screen readers. */
  @media (max-height: 520px) {
    .ap-pad {
      gap: 0.5rem;
      padding: 0.25rem 0.5rem 0.5rem;
      --ap-row: 3.5rem;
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
  }
</style>
