<script lang="ts">
  /**
   * The telemetry display's bar (docs/plans/specs/telemetry-display-window.md): one row on a wide
   * window, two when upright. Left to right:
   * - the title, link state, channel, the "Now" word and the short place. Borderless (no title
   *   bar) it is the drag handle: a press moves the window (`startDragging`, also for a touch).
   *   Windowed the OS title bar moves it; fullscreen nothing does, and it says so;
   * - the page tabs (WAI-ARIA tabs: Left, Right, Home, End move and select);
   * - Follow ("Follow what I'm doing", a switch: the Cockpit page comes back by itself when what
   *   you do in game changes; lib/follow.ts), Mute for alert sounds (only with "In app + sound"),
   *   Start / Stop telemetry (`toggle`, the cockpit's choice: Start whenever the cockpit offers
   *   it, else Stop for both windows; none in a replay or while Live telemetry is off; kept away
   *   from the page tabs, and a disabled Start says why next to it),
   *   the mode (Windowed, Borderless, Fullscreen: a radio group, Left and Right move and pick), and Close (not windowed: the
   *   title bar has one).
   * Every control has an icon and a text label (on a narrow bar, under 560 px, Mute shows the
   * icon only and Start / Stop a short word, both keeping their full name for keyboard and
   * screen reader users); nothing depends on hover. The display window only: the LAN view's
   * paired page has its own bar (RemoteBar.svelte) without these.
   */
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Frame from '@lucide/svelte/icons/frame';
  import LocateFixed from '@lucide/svelte/icons/locate-fixed';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Play from '@lucide/svelte/icons/play';
  import CircleStop from '@lucide/svelte/icons/circle-stop';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import X from '@lucide/svelte/icons/x';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import SoundMuteButton from '@/components/telemetry/SoundMuteButton.svelte';
  import type { StatusTone } from '@/lib/format';
  import { DISPLAY_MODES, DISPLAY_MODE_LABELS, DISPLAY_PAGES, DISPLAY_PAGE_LABELS, barFor, stepPage, toggleReason, type DisplayMode, type DisplayPage, type TelemetryToggle } from '@/lib/display';
  import { cn } from '@/lib/utils';

  let {
    page,
    link,
    channel,
    now,
    place,
    mode,
    pages = DISPLAY_PAGES,
    toggle = null,
    ontoggle = () => {},
    follow,
    onfollow,
    onpage,
    onmode,
    onclose,
    ondrag,
  }: {
    page: DisplayPage;
    /** The link badge (or Replay). */
    link: { tone: StatusTone; label: string } | null;
    channel: string | null;
    /** The game context in one word ("Pilot", "On foot"...). */
    now: string | null;
    /** The short place (the last two parts of the frame's place, or Game.log's). */
    place: string | null;
    mode: DisplayMode;
    /** The pages shown, in order (Actions while it is on). */
    pages?: readonly DisplayPage[];
    /** Start / Stop telemetry, or null for none. */
    toggle?: TelemetryToggle;
    ontoggle?: () => void;
    /** "Follow what I'm doing" is on. */
    follow: boolean;
    onfollow: (on: boolean) => void;
    onpage: (p: DisplayPage) => void;
    onmode: (m: DisplayMode) => void;
    onclose: () => void;
    ondrag: () => void;
  } = $props();

  let list = $state<HTMLDivElement | null>(null);
  let modes = $state<HTMLDivElement | null>(null);
  const shows = $derived(barFor(mode));
  /** Why Start is disabled: next to it, and read out with it (no hover on a touch panel). */
  const reason = $derived(toggleReason(toggle));
  /** The narrow bar's short word (a bare icon would read as a checkbox). */
  const shortToggle = $derived(toggle ? (toggle.busy ? 'Starting' : toggle.kind === 'stop' ? 'Stop' : 'Start') : '');
  const MODE_ICONS = { windowed: AppWindow, borderless: Frame, fullscreen: Maximize } as const;

  function pickMode(m: DisplayMode) {
    if (m !== mode) onmode(m);
    modes?.querySelector<HTMLButtonElement>(`#td-mode-${m}`)?.focus();
  }

  /** Left and Right move through the modes and pick (WAI-ARIA radio group). */
  function onModeKey(e: KeyboardEvent) {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const i = DISPLAY_MODES.indexOf(mode);
    pickMode(DISPLAY_MODES[(i + step + DISPLAY_MODES.length) % DISPLAY_MODES.length]!);
  }

  function go(p: DisplayPage) {
    onpage(p);
    list?.querySelector<HTMLButtonElement>(`#td-tab-${p}`)?.focus();
  }

  function onKey(e: KeyboardEvent) {
    const next = e.key === 'ArrowRight' ? stepPage(page, 1, pages) : e.key === 'ArrowLeft' ? stepPage(page, -1, pages) : e.key === 'Home' ? pages[0] : e.key === 'End' ? pages[pages.length - 1] : null;
    if (!next) return;
    e.preventDefault();
    go(next);
  }

  /** A press on the handle moves the borderless window (mouse, pen or touch); windowed the title bar does, fullscreen nothing. */
  function onDown(e: PointerEvent) {
    if (!shows.drag || (e.pointerType === 'mouse' && e.button !== 0)) return;
    ondrag();
  }

  const handleLabel = $derived(
    mode === 'fullscreen'
      ? 'Telemetry display (fullscreen: pick Windowed or Borderless to move the window)'
      : mode === 'windowed'
        ? 'Telemetry display (move the window by its title bar)'
        : 'Telemetry display: press and drag here to move the window',
  );
</script>

<header class="td-bar @container/bar bg-card/80 flex flex-wrap items-center gap-2 border-b px-2 py-1.5">
  <div
    class={cn('td-handle flex min-h-11 min-w-0 flex-1 basis-full flex-wrap items-center gap-x-3 gap-y-0.5 rounded-lg px-2 @min-[1440px]/bar:basis-0 @min-[1440px]/bar:flex-nowrap', shows.drag ? 'cursor-grab active:cursor-grabbing' : 'cursor-default')}
    data-tauri-drag-region={shows.drag ? '' : undefined}
    data-mode={mode}
    onpointerdown={onDown}
    role="group"
    aria-label={handleLabel}
  >
    {#if mode !== 'windowed'}<GripVertical class={cn('size-5 shrink-0', shows.drag ? 'text-muted-foreground' : 'text-muted-foreground/40')} aria-hidden="true" />{/if}
    <span class="font-display shrink-0 text-[14px] font-semibold tracking-wide">Telemetry</span>
    {#if link}<ToneBadge tone={link.tone} label={link.label} />{/if}
    {#if channel}<span class="shrink-0 text-[13px]"><span class="text-muted-foreground">Channel</span> <span class="font-medium">{channel}</span></span>{/if}
    {#if now}<span class="shrink-0 text-[13px]"><span class="text-muted-foreground">Now:</span> <span class="font-medium">{now}</span></span>{/if}
    {#if place}<span class="text-muted-foreground min-w-0 truncate text-[13px]">{place}</span>{/if}
    {#if shows.drag}<span class="text-muted-foreground ml-auto hidden min-w-0 truncate text-[12px] @min-[1440px]/bar:inline">Drag here to move</span>{/if}
  </div>

  <div bind:this={list} role="tablist" aria-label="Pages" tabindex="-1" class="flex flex-1 items-center gap-2 @min-[1440px]/bar:flex-none" onkeydown={onKey}>
    {#each pages as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 inline-flex h-11 min-w-[5.5rem] flex-1 items-center @min-[1440px]/bar:min-w-[7.5rem] justify-center rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2',
          page === p ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{DISPLAY_PAGE_LABELS[p]}</button
      >
    {/each}
  </div>

  <div class="ml-auto flex flex-wrap items-center justify-end gap-2">
    <button
      type="button"
      role="switch"
      aria-checked={follow}
      aria-label="Follow what I'm doing"
      title="Follow what I'm doing: the Cockpit page comes back by itself when what you do in game changes, once the window is left alone for 10 seconds"
      class={cn(
        'focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2 @max-[560px]/bar:gap-1.5 @max-[560px]/bar:px-2 @max-[560px]/bar:text-[13px]',
        follow ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
      )}
      onclick={() => onfollow(!follow)}><LocateFixed class="size-5" aria-hidden="true" /> Follow</button
    >
    <SoundMuteButton touch compact />
    {#if toggle}
      <!-- Away from the page tabs (a mis-tap there stops both windows): after Follow and Mute. -->
      <div class="flex items-center gap-2">
        <button
          type="button"
          aria-label={toggle.label}
          aria-describedby={reason ? 'td-toggle-why' : undefined}
          title={toggle.kind === 'stop' ? 'Stop reading the game, for both windows' : (reason ?? 'Start reading the game')}
          disabled={toggle.disabled}
          data-telemetry-toggle={toggle.kind}
          class={cn(
            'focus-visible:ring-ring/60 inline-flex h-11 min-w-11 items-center justify-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2 disabled:opacity-50 @max-[560px]/bar:gap-1.5 @max-[560px]/bar:px-2 @max-[560px]/bar:text-[13px]',
            toggle.kind === 'start' ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-foreground bg-transparent',
          )}
          onclick={ontoggle}
        >
          {#if toggle.busy}<LoaderCircle class="size-5 animate-spin" aria-hidden="true" />{:else if toggle.kind === 'stop'}<CircleStop class="size-5" aria-hidden="true" />{:else}<Play class="size-5" aria-hidden="true" />{/if}
          <span class="@max-[560px]/bar:hidden" aria-hidden="true">{toggle.label}</span>
          <span class="hidden @max-[560px]/bar:inline" aria-hidden="true">{shortToggle}</span>
        </button>
        {#if reason}<span id="td-toggle-why" class="text-muted-foreground text-[13px] @max-[560px]/bar:sr-only">{reason}</span>{/if}
      </div>
    {/if}
    <div bind:this={modes} role="radiogroup" aria-label="Window mode" tabindex="-1" class="td-modes flex items-center gap-2" onkeydown={onModeKey}>
      {#each DISPLAY_MODES as m (m)}
        {@const Icon = MODE_ICONS[m]}
        <button
          id="td-mode-{m}"
          type="button"
          role="radio"
          aria-checked={mode === m}
          tabindex={mode === m ? 0 : -1}
          class={cn(
            'focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2 @max-[560px]/bar:gap-1.5 @max-[560px]/bar:px-2 @max-[560px]/bar:text-[13px]',
            mode === m ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
          )}
          onclick={() => pickMode(m)}><Icon class="size-5" aria-hidden="true" /> {DISPLAY_MODE_LABELS[m]}</button
        >
      {/each}
    </div>
    {#if shows.close}
      <button type="button" class="focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2 @max-[560px]/bar:gap-1.5 @max-[560px]/bar:px-2 @max-[560px]/bar:text-[13px]" onclick={onclose}>
        <X class="size-5" aria-hidden="true" /> Close
      </button>
    {/if}
  </div>
</header>
