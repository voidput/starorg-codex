<script lang="ts">
  /**
   * The telemetry display's bar (docs/plans/specs/telemetry-display-window.md): one slim row,
   * 48 px in all (44 px targets, 2 px above and below, a hairline under it drawn inside, no
   * margin), never wrapping. Left to right:
   * - the title (from 1100 px of bar), the link state as a dot and its word, then channel, the
   *   "Now" word and the short place on one line that truncates. Borderless (no title
   *   bar) it is the drag handle: a press moves the window (`startDragging`, also for a touch).
   *   Windowed the OS title bar moves it; fullscreen nothing does, and it says so;
   * - the page tabs as one segmented control (WAI-ARIA tabs: Left, Right, Home, End move and select);
   * - Follow ("Follow what I'm doing", a switch: the Cockpit page comes back by itself when what
   *   you do in game changes; lib/follow.ts), Mute for alert sounds (only with "In app + sound"),
   *   Start / Stop telemetry (`toggle`, the cockpit's choice: Start whenever the cockpit offers
   *   it, else Stop for both windows; none in a replay or while Live telemetry is off; kept away
   *   from the page tabs, and a disabled Start says why next to it),
   *   the mode as one button naming it that opens the three choices (Windowed, Borderless,
   *   Fullscreen: a radio group, Left and Right move and pick, a tap picks and closes, Escape or
   *   a press elsewhere closes), and Close (not windowed: the title bar has one).
   * Every control has an icon and a short word; on a narrower bar the words go (Follow, the mode
   * and Close under 1400 px, Start / Stop under 1100 px, Mute under 560 px) and the full name
   * stays for keyboard and screen reader users; nothing depends on hover. The display window only: the LAN view's
   * paired page has its own bar (RemoteBar.svelte) without these.
   * Motion (spec 3.4, app.css): every key gives under a finger (`press`, 120 ms, transform), the
   * chosen tab's fill fades over (`tab-fill`, opacity) and a new link state rises in (lib/motion.ts);
   * none under reduce motion.
   */
  import { tick } from 'svelte';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Frame from '@lucide/svelte/icons/frame';
  import LocateFixed from '@lucide/svelte/icons/locate-fixed';
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Play from '@lucide/svelte/icons/play';
  import CircleStop from '@lucide/svelte/icons/circle-stop';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import X from '@lucide/svelte/icons/x';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import SoundMuteButton from '@/components/telemetry/SoundMuteButton.svelte';
  import type { StatusTone } from '@/lib/format';
  import { DISPLAY_MODES, DISPLAY_MODE_LABELS, DISPLAY_PAGES, DISPLAY_PAGE_LABELS, barFor, stepPage, toggleReason, type DisplayMode, type DisplayPage, type TelemetryToggle } from '@/lib/display';
  import { cn } from '@/lib/utils';
  import { rise } from '@/lib/motion';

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

  /** The mode menu is open. */
  let menu = $state(false);
  let modeBtn = $state<HTMLButtonElement | null>(null);
  const ModeIcon = $derived(MODE_ICONS[mode]);
  /** A pick by tap closes the menu (focus back on its button); keys move through it open. */
  function pickMode(m: DisplayMode, close = false) {
    if (m !== mode) onmode(m);
    if (close) {
      menu = false;
      modeBtn?.focus();
    } else modes?.querySelector<HTMLButtonElement>(`#td-mode-${m}`)?.focus();
  }
  /** Open (focus on the checked choice, so keys go on from there) or close the menu. */
  async function toggleMenu() {
    menu = !menu;
    if (!menu) return;
    await tick();
    modes?.querySelector<HTMLButtonElement>('[aria-checked="true"]')?.focus();
  }
  /** Focus moved to another control outside the menu and its button (Tab away): closed. A
   *  focus with no new target (a tap WebKit does not focus) leaves it to `outside`. */
  function leave(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (!menu || !to) return;
    if (!(e.currentTarget as HTMLElement).contains(to)) menu = false;
  }
  /** A press anywhere else closes the menu. */
  function outside(e: PointerEvent) {
    if (!menu) return;
    const t = e.target as Node | null;
    if (t && (modes?.contains(t) || modeBtn?.contains(t))) return;
    menu = false;
  }
  /** Escape closes the menu first (before the window's own Escape leaves full screen). */
  function menuEscape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !menu) return;
    e.stopPropagation();
    e.preventDefault();
    menu = false;
    modeBtn?.focus();
  }
  const DOT = { success: 'bg-success', warning: 'bg-warning', info: 'bg-info', muted: 'bg-muted-foreground', destructive: 'bg-destructive' } as const;
  const DOT_TEXT = { success: 'text-success', warning: 'text-warning', info: 'text-info', muted: 'text-muted-foreground', destructive: 'text-destructive' } as const;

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
      ? 'Cockpit display (fullscreen: pick Windowed or Borderless to move the window)'
      : mode === 'windowed'
        ? 'Cockpit display (move the window by its title bar)'
        : 'Cockpit display: press and drag here to move the window',
  );
</script>

<svelte:window onpointerdown={outside} onkeydowncapture={menuEscape} />

<!-- One slim row that never wraps: the status line truncates first, then the words of Follow and
     Start / Stop go (icon only, full name kept), the tabs shrink last. -->
<header class="td-bar @container/bar bg-card/80 flex h-12 shrink-0 flex-nowrap items-center gap-2 px-2 py-0.5 shadow-[inset_0_-1px_0_var(--color-border)]">
  <div
    class={cn('td-handle flex min-h-11 min-w-0 flex-1 flex-nowrap items-center gap-x-2.5 rounded-lg px-1.5', shows.drag ? 'cursor-grab active:cursor-grabbing' : 'cursor-default')}
    data-tauri-drag-region={shows.drag ? '' : undefined}
    data-mode={mode}
    onpointerdown={onDown}
    role="group"
    aria-label={handleLabel}
  >
    {#if mode !== 'windowed'}<GripVertical class={cn('size-5 shrink-0', shows.drag ? 'text-muted-foreground' : 'text-muted-foreground/40')} aria-hidden="true" />{/if}
    <span class="font-display shrink-0 text-[13px] font-semibold tracking-wide @max-[1100px]/bar:sr-only">Telemetry</span>
    {#if link}
      <!-- The link as a dot and its word (never colour alone). -->
      <!-- A new link state (Connected, Stopped, Replay…) rises in; the dot and word change together. -->
      {#key link.label}
        <span class={cn('inline-flex shrink-0 items-center gap-1.5 text-[13px] font-medium', DOT_TEXT[link.tone])} data-link-state in:rise>
          <span class={cn('size-2 shrink-0 rounded-full', DOT[link.tone])} aria-hidden="true"></span>{link.label}
        </span>
      {/key}
    {/if}
    <span class="text-muted-foreground min-w-0 truncate text-[13px]" data-bar-line>
      {#if channel}<span class="text-foreground font-medium">{channel}</span>{/if}{#if channel && (now || place)}<span aria-hidden="true">{' · '}</span>{/if}{#if now}<span><span class="sr-only">Now: </span><span class="text-foreground font-medium">{now}</span></span>{/if}{#if now && place}<span aria-hidden="true">{' · '}</span>{/if}{#if place}<span>{place}</span>{/if}
    </span>
  </div>

  <div bind:this={list} role="tablist" aria-label="Pages" tabindex="-1" class="td-tabs bg-muted/40 flex shrink-0 items-center gap-2 rounded-lg" onkeydown={onKey}>
    {#each pages as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p ? 0 : -1}
        class={cn(
          'tab-fill press focus-visible:ring-ring/60 relative isolate inline-flex h-11 min-w-11 items-center justify-center rounded-md px-3 text-[13px] font-medium outline-none focus-visible:ring-2 @max-[900px]/bar:px-2',
          page === p ? 'text-foreground' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{DISPLAY_PAGE_LABELS[p]}</button
      >
    {/each}
  </div>

  <div class="flex shrink-0 flex-nowrap items-center gap-2">
    <button
      type="button"
      role="switch"
      aria-checked={follow}
      aria-label="Follow what I'm doing"
      title="Follow what I'm doing: the Cockpit page comes back by itself when what you do in game changes, once the window is left alone for 10 seconds"
      class={cn(
        'press focus-visible:ring-ring/60 inline-flex h-11 min-w-11 items-center justify-center gap-1.5 rounded-lg border px-2.5 text-[13px] font-medium outline-none focus-visible:ring-2',
        follow ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
      )}
      onclick={() => onfollow(!follow)}><LocateFixed class="size-5" aria-hidden="true" /><span class="@max-[1400px]/bar:hidden" aria-hidden="true">Follow</span></button
    >
    <SoundMuteButton touch compact />
    {#if toggle}
      <!-- Away from the page tabs (a mis-tap there stops both windows): after Follow and Mute. -->
      <button
        type="button"
        aria-label={toggle.label}
        aria-describedby={reason ? 'td-toggle-why' : undefined}
        title={toggle.kind === 'stop' ? 'Stop reading the game, for both windows' : (reason ?? 'Start reading the game')}
        disabled={toggle.disabled}
        data-telemetry-toggle={toggle.kind}
        class={cn(
          'press focus-visible:ring-ring/60 inline-flex h-11 min-w-11 items-center justify-center gap-1.5 rounded-lg border px-2.5 text-[13px] font-medium outline-none focus-visible:ring-2 disabled:opacity-50',
          toggle.kind === 'start' ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-foreground bg-transparent',
        )}
        onclick={ontoggle}
      >
        {#if toggle.busy}<LoaderCircle class="size-5 animate-spin" aria-hidden="true" />{:else if toggle.kind === 'stop'}<CircleStop class="size-5" aria-hidden="true" />{:else}<Play class="size-5" aria-hidden="true" />{/if}
        <span class="@max-[1100px]/bar:hidden" aria-hidden="true">{shortToggle}</span>
      </button>
      {#if reason}<span id="td-toggle-why" class="text-muted-foreground max-w-56 truncate text-[13px] @max-[1400px]/bar:sr-only">{reason}</span>{/if}
    {/if}
    <!-- The window mode: one button naming the mode; it opens the three choices (a radio group). -->
    <!-- A disclosure (aria-expanded), not a menu: the three choices are a radio group. Focus
         leaving it for another control closes it. -->
    <div class="relative" onfocusout={leave}>
      <button
        bind:this={modeBtn}
        id="td-mode"
        type="button"
        aria-expanded={menu}
        aria-controls="td-modes"
        aria-label="Window mode: {DISPLAY_MODE_LABELS[mode]}"
        class={cn('press focus-visible:ring-ring/60 inline-flex h-11 min-w-11 items-center justify-center gap-1.5 rounded-lg border px-2.5 text-[13px] font-medium outline-none focus-visible:ring-2', menu ? 'border-primary/60 bg-primary/15' : 'bg-transparent')}
        onclick={toggleMenu}
      >
        <ModeIcon class="size-5" aria-hidden="true" /><span class="@max-[1400px]/bar:hidden" aria-hidden="true">{DISPLAY_MODE_LABELS[mode]}</span><ChevronDown class="size-4 opacity-70" aria-hidden="true" />
      </button>
      <div
        bind:this={modes}
        id="td-modes"
        role="radiogroup"
        aria-label="Window mode"
        tabindex="-1"
        hidden={!menu}
        class="td-modes bg-popover text-popover-foreground absolute top-[calc(100%+0.5rem)] right-0 z-50 grid min-w-44 gap-2 rounded-lg border p-2 shadow-lg"
        onkeydown={onModeKey}
      >
        {#each DISPLAY_MODES as m (m)}
          {@const Icon = MODE_ICONS[m]}
          <button
            id="td-mode-{m}"
            type="button"
            role="radio"
            aria-checked={mode === m}
            tabindex={mode === m ? 0 : -1}
            class={cn(
              'press focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2',
              mode === m ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
            )}
            onclick={() => pickMode(m, true)}><Icon class="size-5" aria-hidden="true" /> {DISPLAY_MODE_LABELS[m]}</button
          >
        {/each}
      </div>
    </div>
    {#if shows.close}
      <button type="button" aria-label="Close" class="press focus-visible:ring-ring/60 inline-flex h-11 min-w-11 items-center justify-center gap-1.5 rounded-lg border px-2.5 text-[13px] font-medium outline-none focus-visible:ring-2" onclick={onclose}>
        <X class="size-5" aria-hidden="true" /> <span class="@max-[1400px]/bar:hidden" aria-hidden="true">Close</span>
      </button>
    {/if}
  </div>
</header>
