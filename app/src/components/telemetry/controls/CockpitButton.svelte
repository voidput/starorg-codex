<script lang="ts">
  /**
   * The cockpit's one press surface (docs/plans/specs/telemetry-interactive-cockpit.md, stage
   * 1.5): a lamp lens, the Shields gauge, a pill, a readout cell, a NAV / SCM segment or an inline
   * "Turn on" presses its game action directly. What it presses and whether it can come from the
   * cockpit (lib/cockpit/cockpitPress.svelte.ts); the press itself from the hold machine
   * (lib/cockpit/hold.ts): a tap; a holdable action sends how long it was held (10 s at most); a
   * dangerous one is held 1 s to arm and sent on release (armed for 3 s); Shields and G-safe
   * switch on with a tap and off with a 0.6 s hold. Sliding off, a scroll or swipe taking over
   * (with touch events alone: a tap's finger more than 12 px from where it began, a touchmove the
   * engine no longer lets us cancel, or any scroll while it is down),
   * Escape (wherever focus is), the window losing focus, what it presses changing mid-press:
   * nothing is sent. The action is pinned at the press: a release sends only what was pressed.
   * The browser's click is tied to its press (even a press made while the control was inert, or
   * released long after): only an assistive click (no pointer or key before it) is passed on, as a
   * tap or the PC's dialog for a dangerous action; a key released early on a dangerous control
   * opens that dialog too.
   * Pointer and touch events both feed the hold machine through one press gate (hold.ts
   * `gateStep`): one finger is one press, however the engine reports it. A held control
   * (`cb-hold`: arm, hold-off, holdable) takes `touch-action: none`, so a drifting finger never
   * becomes a scroll or a page swipe; a plain tap (`cb-tap`) keeps `manipulation`.
   *
   * - A real <button>: `aria-pressed` only for verified two-state switches (not the Gear cell,
   *   whose state is its word), `aria-disabled` (focus stays) with the reason by
   *   `aria-describedby` (the window's reason is the cockpit's one line), `aria-busy` while the
   *   press waits. The hint and "not verified" texts are described, never part of the name. No
   *   live region here: the cockpit's one status speaks.
   * - State by colour, word and shape: the corner badge carries the switch word (ON, OFF, "–" not reported; none
   *   for a state the game does not confirm: the power mark alone) or a one-shot action's word (PING,
   *   QDRV only its triangle); a red triangle marks a control held 1 s to arm, and the gauge says TAP: ON or
   *   HOLD: OFF. On is a second, inset pixel of accent (a lamp lens: its full accent edge and a
   *   tint, never a thicker edge, so the ten lenses keep one box); busy a dashed 2 px accent edge; inert a
   *   dashed 1 px muted edge (the box never changes size); armed a solid red plate (the gauge: a
   *   red frame and a red label, its value still showing).
   * - Words over the face (a plate of the same size, the name on top): the hold's seconds,
   *   RELEASE TO SEND / RELEASE = OFF, the answer, and for 1.5 s why nothing was sent (HOLD 1 S,
   *   NOT SENT, HOLD = OFF).
   * - The ring is drawn by the hold, never on its own: a hold's full track at once with an arc
   *   going round every 2 s; arming fills once. With reduced motion it moves in four steps and the
   *   countdown stays in words.
   */
  import { onDestroy, untrack, type Snippet } from 'svelte';
  import Power from '@lucide/svelte/icons/power';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { HoldDriver, gateStep, holdLine, holdProgress, idleGate, idleHold, isPrimaryPress, keyEvent, travel, type GateInput, type GatePass, type HoldMode, type HoldResult, type Rect } from '@/lib/cockpit/hold';
  import { cockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { COCKPIT_CONTROLS, type CockpitControl } from '@/lib/cockpit/cockpitControls';
  import { controls } from '@/lib/stores/controls.svelte';
  import { cn } from '@/lib/utils';

  let {
    control,
    look = 'cell',
    label,
    short = undefined,
    face,
    pressed = undefined,
    tapOnly = false,
    badge: showBadge = true,
    tone = '',
    class: klass = '',
  }: {
    control: CockpitControl;
    /** `lens`: a lamp; `overlay`: over a gauge (covers its parent); `cell`: a readout; `pill`: a
     *  system pill; `segment`: one of NAV / SCM; `inline`: a small word button ("Turn on", "Reset"). */
    look?: 'lens' | 'overlay' | 'cell' | 'pill' | 'segment' | 'inline';
    /** The element's name for screen readers ("Shields", "Power lamp"). */
    label: string;
    /** The short name over the plate's words ("PWR", "Lights"), so the control stays named. */
    short?: string;
    /** The visible face; gets the corner badge to place. */
    face?: Snippet<[Snippet]>;
    /** A segment's own lit state (the mode it shows); null: never `aria-pressed`; else the choice's. */
    pressed?: boolean | null;
    /** Only ever a tap (an inline "Turn on"): no hold for off. */
    tapOnly?: boolean;
    badge?: boolean;
    /** Extra classes for the resting state (a lamp's level). */
    tone?: string;
    class?: string;
  } = $props();

  const cp = cockpitPress()!;
  const uid = $props.id();
  const v = $derived(cp.view(control));
  const mode = $derived<HoldMode>(tapOnly ? 'tap' : v.choice.mode);
  const inert = $derived(!!v.disabled || v.pending);
  const fixed = $derived(!!COCKPIT_CONTROLS[control].fixed);
  let el = $state<HTMLButtonElement | null>(null);

  let hs = $state(idleHold('tap'));
  let now = $state(0);
  let rect: Rect | null = null;
  /** What the press pressed (its choice at pointer or key down): the release sends only that. */
  let pin: { tap: string | null; off: string | null } | null = null;
  const driver = new HoldDriver(
    untrack(() => mode),
    (r: HoldResult) => onResult(r),
  );
  function onResult(r: HoldResult) {
    hs = r.state;
    now = Date.now();
    if (r.note) cp.note(r.note, control);
    if (r.send) {
      const send = tapOnly && r.send.kind === 'click' ? { kind: 'tap' as const } : r.send;
      cp.press(control, send, el, r.send.kind === 'click' ? null : pin);
    }
  }
  function step(ev: Parameters<HoldDriver['dispatch']>[0]) {
    driver.dispatch(ev);
    hs = driver.state;
    now = Date.now();
  }
  $effect(() => driver.setMode(mode));
  // Turned inert mid-press (the link went stale, actions went off): cancelled, nothing sent.
  $effect(() => {
    if (inert && untrack(() => hs.phase) !== 'idle') untrack(() => step({ kind: 'cancel', reason: 'disabled' }));
  });
  // What it presses changed mid-press (the state, a failed read, another ship): cancelled.
  const target = $derived(`${v.choice.tap}|${v.choice.off}|${controls.shipClass}`);
  $effect(() => {
    void target;
    if (untrack(() => hs.phase) !== 'idle') untrack(() => step({ kind: 'cancel', reason: 'changed' }));
  });
  onDestroy(() => driver.dispose());

  // The ring follows the hold while it shows (and only then).
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  $effect(() => {
    if (hs.phase === 'idle' || !hs.ring) return;
    let raf = 0;
    const tick = () => {
      now = Date.now();
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });
  const progress = $derived(holdProgress(hs, now, reduced));
  const pressing = $derived(hs.phase !== 'idle');
  const armed = $derived(hs.phase === 'armed' || (hs.mode === 'tap_on_hold_off' && hs.ready));

  function begin(by: 'pointer' | 'key') {
    pin = { tap: v.choice.tap, off: v.choice.off };
    step({ kind: 'down', by });
  }
  /** One physical press, whichever events the engine sends (pointer events, touch events, or
   *  touch events then compatibility mouse events: WebKitGTK), counted once (`gateStep`). */
  let gate = idleGate();
  let settleTimer: ReturnType<typeof setTimeout> | null = null;
  function gated(input: GateInput): GatePass {
    const r = gateStep(gate, input);
    gate = r.state;
    return r.pass;
  }
  /** Where the touch press began (touch events: a pan is told apart by how far it went). */
  let from: { x: number; y: number } | null = null;
  function startAt(t: HTMLElement, at: { x: number; y: number } | null = null) {
    const r = t.getBoundingClientRect();
    rect = { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
    from = at;
    // A press over an unfinished one (its release was lost) restarts the press (hold.ts `down`).
    begin('pointer');
  }
  function down(e: PointerEvent) {
    if (!isPrimaryPress(e)) return;
    if (gated({ kind: 'pointerdown', pointerType: e.pointerType ?? '', now: Date.now() }) !== 'down') return;
    // Inert: nothing starts, but the press owes its click (released once free, it sends nothing).
    if (inert) return step({ kind: 'touch', by: 'pointer' });
    const t = e.currentTarget as HTMLElement;
    try {
      t.setPointerCapture(e.pointerId);
    } catch {
      /* the pointer is gone already */
    }
    startAt(t);
  }
  function move(e: PointerEvent) {
    if (gated({ kind: 'pointermove', pointerType: e.pointerType ?? '', now: Date.now() }) !== 'move') return;
    if (hs.phase === 'idle' || !rect) return;
    step({ kind: 'move', x: e.clientX, y: e.clientY, rect });
  }
  function up(e: PointerEvent) {
    if (!isPrimaryPress(e)) return;
    if (gated({ kind: 'pointerup', pointerType: e.pointerType ?? '', now: Date.now() }) !== 'up') return;
    if (hs.phase !== 'idle') step({ kind: 'up', by: 'pointer' });
  }
  function pcancel(e: PointerEvent) {
    if (gated({ kind: 'pointercancel', pointerType: e.pointerType ?? '', now: Date.now() }) === 'cancel') cancel('pointercancel');
  }
  /** A lost capture cancels only when no release follows in the same turn (WebKit may send it
   *  before the pointerup it belongs to). */
  function lost() {
    gated({ kind: 'lost', now: Date.now() });
    if (settleTimer) clearTimeout(settleTimer);
    settleTimer = setTimeout(() => {
      settleTimer = null;
      if (gated({ kind: 'settle', now: Date.now() }) === 'cancel') cancel('lostpointercapture');
    }, 0);
  }
  const ids = (e: TouchEvent) => Array.from(e.changedTouches ?? [], (t) => t.identifier);
  function tstart(e: TouchEvent) {
    const t = e.changedTouches?.[0];
    if (!t) return;
    if (gated({ kind: 'touchstart', id: t.identifier, only: (e.touches?.length ?? 1) <= 1, now: Date.now() }) !== 'down') return;
    if (inert) return step({ kind: 'touch', by: 'pointer' });
    startAt(e.currentTarget as HTMLElement, { x: t.clientX, y: t.clientY });
    // A scroll anywhere while a touch tap is down: the engine took the gesture (no touchcancel
    // says so), nothing is sent.
    if (mode === 'tap') watchScroll(true);
  }
  function onScroll() {
    if (gate.owner === 'touch' && hs.phase !== 'idle' && hs.mode === 'tap') step({ kind: 'cancel', reason: 'scrolled' });
  }
  let scrollWatched = false;
  function watchScroll(on: boolean) {
    if (on === scrollWatched || typeof document === 'undefined') return;
    scrollWatched = on;
    if (on) document.addEventListener('scroll', onScroll, { capture: true, passive: true });
    else document.removeEventListener('scroll', onScroll, { capture: true });
  }
  function tmove(e: TouchEvent) {
    if (gated({ kind: 'touchmove', ids: ids(e), now: Date.now() }) !== 'move') return;
    // A hold is never turned into a pan (where touch-action is not honoured).
    if (mode !== 'tap' && e.cancelable) e.preventDefault();
    const t = Array.from(e.changedTouches ?? []).find((x) => x.identifier === gate.touchId) ?? e.changedTouches?.[0];
    if (hs.phase === 'idle' || !rect || !t) return;
    // A tap's move the engine will not let us cancel: it is panning already.
    if (mode === 'tap' && !e.cancelable) return step({ kind: 'cancel', reason: 'scrolled' });
    step({ kind: 'move', x: t.clientX, y: t.clientY, rect, travel: from ? travel(from, { x: t.clientX, y: t.clientY }) : undefined });
  }
  function tend(e: TouchEvent) {
    watchScroll(false);
    const pass = gated({ kind: e.type === 'touchcancel' ? 'touchcancel' : 'touchend', ids: ids(e), now: Date.now() });
    if (pass === 'up' && hs.phase !== 'idle') step({ kind: 'up', by: 'pointer' });
    else if (pass === 'cancel') cancel('pointercancel');
  }
  // Touch listeners by hand: a hold's touchmove must be able to prevent the pan (not passive).
  $effect(() => {
    const b = el;
    if (!b) return;
    b.addEventListener('touchstart', tstart, { passive: true });
    b.addEventListener('touchmove', tmove, { passive: false });
    b.addEventListener('touchend', tend, { passive: true });
    b.addEventListener('touchcancel', tend, { passive: true });
    return () => {
      b.removeEventListener('touchstart', tstart);
      b.removeEventListener('touchmove', tmove);
      b.removeEventListener('touchend', tend);
      b.removeEventListener('touchcancel', tend);
      watchScroll(false);
      if (settleTimer) clearTimeout(settleTimer);
    };
  });
  const cancel = (reason: 'pointercancel' | 'lostpointercapture' | 'blur' | 'hidden') => {
    if (hs.phase !== 'idle') step({ kind: 'cancel', reason });
  };
  function key(e: KeyboardEvent) {
    const k = keyEvent({ type: e.type === 'keyup' ? 'keyup' : 'keydown', key: e.key, repeat: e.repeat }, 0);
    if (k.prevent) e.preventDefault();
    if (!k.event || k.event.kind === 'cancel') return; // Escape: the window's listener below
    if (k.event.kind === 'down') {
      if (inert) step({ kind: 'touch', by: 'key' });
      else begin('key');
    } else if (k.event.kind === 'up') step({ kind: 'up', by: 'key' });
  }
  /** Escape cancels a press wherever focus is (a touch hold does not focus the button), before
   *  the window's own Escape (leave full screen) sees it. */
  function escape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || hs.phase === 'idle') return;
    e.stopPropagation();
    e.preventDefault();
    step({ kind: 'cancel', reason: 'escape' });
  }
  function click(e: MouseEvent) {
    // `detail` 0: no pointer behind it (a screen reader, a switch). The machine decides.
    step({ kind: 'click', assistive: e.detail === 0 });
  }
  const noMenu = (e: Event) => e.preventDefault();

  // ---- what it shows ----------------------------------------------------------------------------
  const isPressed = $derived(pressed !== undefined ? pressed : v.choice.pressed);
  const busy = $derived(v.pending || v.choice.moving);
  /** Small faces (everything but the gauge): the hold, armed, the answer and the wait cover the
   *  face as a plate of the same size, so nothing moves; the name stays on top. */
  const small = $derived(look !== 'overlay');
  const plateName = $derived(look === 'lens' || look === 'cell' || look === 'pill' ? (short ?? null) : null);
  const plate = $derived.by((): { text: string; cls: string } | null => {
    if (!small) return null;
    if (pressing && armed) return { text: hs.mode === 'tap_on_hold_off' ? 'RELEASE = OFF' : 'RELEASE TO SEND', cls: 'bg-destructive text-background' };
    if (pressing && hs.ring) {
      const secs = holdLine(hs, now)?.match(/(\d+\.\d) s/)?.[1] ?? '';
      return { text: secs ? `HOLD ${secs}\u00a0s` : 'HOLD', cls: 'bg-card text-foreground' };
    }
    if (pressing) return null;
    if (v.hint) return { text: v.hint, cls: 'bg-card text-warning' };
    if (v.word) return { text: v.word.text, cls: cn('bg-card', v.word.ok ? 'text-success' : 'text-warning') };
    if (v.phase) return { text: look === 'segment' || look === 'inline' ? '…' : v.phase === 'sending' ? 'Sending…' : 'Waiting…', cls: 'bg-card text-foreground' };
    return null;
  });
  /** The badge's text, tone and mark: the hold first, then (the gauge) why nothing was sent, the
   *  answer and the wait, then the state (with TAP: ON / HOLD: OFF on the gauge). */
  const badgeOut = $derived.by((): { text: string; cls: string; mark: 'arm' | 'power' | null; cue?: string | null } | null => {
    if (pressing && hs.ring) {
      if (small) return null;
      const line = holdLine(hs, now);
      if (armed) return { text: line ?? 'Release', cls: 'bg-destructive text-background px-1.5 py-1 text-[13px]', mark: null };
      return line ? { text: line, cls: 'text-foreground', mark: null } : null;
    }
    if (!small && v.hint) return { text: v.hint, cls: 'text-warning', mark: null };
    if (!small && v.word) return { text: v.word.text, cls: v.word.ok ? 'text-success' : 'text-warning', mark: null };
    if (!small && v.phase) return { text: v.phase === 'sending' ? 'Sending…' : 'Waiting…', cls: 'text-foreground', mark: null };
    if (!showBadge || look === 'segment' || look === 'inline') return null;
    const c = v.choice;
    const cue = look === 'overlay' && mode === 'tap_on_hold_off' ? (c.tap ? 'TAP: ON' : c.off ? 'HOLD: OFF' : null) : null;
    return {
      text: c.badge,
      cue,
      cls: c.claim === 'on' ? 'text-success' : 'text-muted-foreground',
      mark: mode === 'arm' ? 'arm' : fixed ? null : 'power',
    };
  });
  /** A reason of its own (not the window's): on the element, in words. */
  const ownReason = $derived(v.disabled && !v.windowWide ? v.disabled : null);
  /** On a lens (a narrow phone lens) the reason in its short words; the full text is described. */
  const ownReasonShown = $derived(look === 'lens' && ownReason === 'On the PC only' ? 'PC only' : ownReason);
  const hint = $derived(
    mode === 'arm' ? 'Hold 1 second to arm, then let go to send.' : mode === 'tap_on_hold_off' ? 'Tap to switch on, hold 0.6 seconds to switch off.' : mode === 'holdable' ? 'Tap, or hold to hold the key (up to 10 seconds).' : null,
  );
  const describedBy = $derived(
    [v.disabled ? (v.windowWide ? cp.reasonId : `${uid}-why`) : null, hint && !v.disabled ? `${uid}-hint` : null, v.choice.unverified && look !== 'segment' && look !== 'inline' ? `${uid}-unv` : null].filter(Boolean).join(' ') || undefined,
  );

  const sizeCls = $derived(cp.touch ? 'min-h-11 min-w-11' : look === 'inline' ? 'min-h-7' : 'min-h-8');
  const lookCls: Record<string, string> = {
    lens: 'grid content-center gap-0.5 rounded-md px-2 py-1 text-left @max-[519px]/tele:content-start @max-[519px]/tele:px-1 @max-[400px]/lamps:content-start @max-[400px]/lamps:px-1',
    overlay: 'cb-overlay absolute inset-0 rounded-[inherit]',
    cell: 'grid content-center gap-0.5 rounded-md px-2 py-1 text-left',
    pill: 'inline-flex items-center gap-2 rounded-full px-3 py-0.5 text-[12px]',
    segment: 'inline-flex items-center justify-center rounded-md px-3 text-[12px] font-semibold tracking-wider uppercase',
    inline: 'inline-flex items-center justify-center rounded-md px-2.5 text-[12px] font-semibold tracking-wide uppercase',
  };
</script>

<svelte:window onblur={() => cancel('blur')} onkeydowncapture={escape} />
<svelte:document onvisibilitychange={() => document.visibilityState !== 'visible' && cancel('hidden')} />

{#snippet badge()}
  {#if badgeOut}
    <span class={cn('cb-badge mono inline-flex shrink-0 items-center gap-0.5 text-[11.5px] leading-none font-semibold whitespace-nowrap', look === 'overlay' && 'bg-card/90 rounded px-1 py-0.5', badgeOut.cls)} data-badge>
      {#if badgeOut.mark === 'arm'}<TriangleAlert class="text-destructive size-3" aria-hidden="true" />{:else if badgeOut.mark === 'power'}<Power class="size-3" aria-hidden="true" />{/if}
      {#if badgeOut.text}<span>{badgeOut.text}</span>{/if}
      <!-- The gauge's TAP: ON / HOLD: OFF goes on a narrow card (the hint stays described). -->
      {#if badgeOut.cue}<span class="cb-cue @max-[15rem]/gauge:hidden">{badgeOut.text ? '· ' : ''}{badgeOut.cue}</span>{/if}
    </span>
  {/if}
{/snippet}

<button
  bind:this={el}
  type="button"
  data-cockpit-btn={control}
  class={cn(
    'cb relative min-w-0 border outline-none select-none',
    mode === 'tap' ? 'cb-tap' : 'cb-hold',
    'focus-visible:ring-foreground focus-visible:ring-offset-card focus-visible:ring-2 focus-visible:ring-offset-2',
    'transition-[background-color,border-color] duration-[80ms] ease-out motion-reduce:transition-none',
    lookCls[look],
    look !== 'overlay' && sizeCls,
    'border-primary/80 bg-transparent',
    tone,
    isPressed && look === 'segment' && 'bg-primary/20 border-primary inset-ring-primary inset-ring',
    // A lens's box never changes with its state (ten equal lenses): on is its colour and badge.
    isPressed && (look === 'lens' || look === 'cell') && !inert && cn('border-primary', !tone && 'bg-primary/10'),
    isPressed && look !== 'segment' && look !== 'overlay' && look !== 'lens' && look !== 'cell' && !inert && 'border-primary inset-ring-primary inset-ring',
    !inert && '[@media(hover:hover)]:hover:bg-foreground/5',
    pressing && !armed && 'bg-foreground/10',
    pressing && armed && small && 'cb-armed border-destructive bg-destructive text-background',
    pressing && armed && !small && 'cb-armed-overlay border-destructive bg-destructive/15 inset-ring-destructive inset-ring',
    busy && !pressing && 'outline-primary border-transparent outline-2 -outline-offset-2 outline-dashed',
    // Inert: a dashed, muted edge on a muted ground whatever the state's colour (the state's
    // words keep their colour and contrast; the window's reason line says why).
    !!v.disabled && !busy && 'cb-off border-muted-foreground/50 bg-muted/40 border-dashed',
    klass,
  )}
  aria-pressed={isPressed === null || isPressed === undefined ? undefined : isPressed}
  aria-disabled={inert ? 'true' : undefined}
  aria-busy={busy || undefined}
  aria-describedby={describedBy}
  aria-label={look === 'overlay' ? label : undefined}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={pcancel}
  onlostpointercapture={lost}
  onblur={() => hs.by === 'key' && cancel('blur')}
  onkeydown={key}
  onkeyup={key}
  onclick={click}
  oncontextmenu={noMenu}
>
  {#if look === 'overlay'}
    <span class="absolute top-2 right-2.5">{@render badge()}</span>
  {:else if face}
    <!-- Inert reads from the dashed edge and the reason; the words keep their contrast. -->
    {@render face(badge)}
  {/if}
  {#if plate}
    <span class={cn('cb-plate mono pointer-events-none absolute inset-0 grid content-center justify-items-center gap-px overflow-hidden rounded-[inherit] px-1 text-center leading-none', plate.cls)} aria-hidden="true" data-badge>
      {#if plateName}<span class="cb-plate-name text-[11.5px] font-semibold tracking-wide uppercase opacity-90">{plateName}</span>{/if}
      <span class={cn('cb-plate-word font-bold tracking-wide', cp.touch ? 'text-[13px] @max-[519px]/tele:text-[11.5px] @max-[519px]/tele:tracking-tight' : 'text-[12px]')}>{plate.text}</span>
    </span>
  {/if}
  {#if ownReason}<span class="text-foreground/85 col-span-full text-[12px] leading-tight font-semibold" aria-hidden="true" data-sub>{ownReasonShown}</span><span id="{uid}-why" class="sr-only" aria-hidden="true">{ownReason}</span>{/if}
  {#if hint}<span id="{uid}-hint" class="sr-only" aria-hidden="true">{hint}</span>{/if}
  {#if v.choice.unverified && look !== 'segment' && look !== 'inline'}<span id="{uid}-unv" class="sr-only" aria-hidden="true">The game does not report this state.</span>{/if}
  {#if pressing && hs.ring}
    {@const hue = armed || mode === 'arm' ? 'text-destructive' : 'text-primary'}
    <svg class="cb-ring pointer-events-none absolute inset-0 size-full overflow-visible" aria-hidden="true">
      {#if mode === 'holdable'}<rect x="1.5" y="1.5" rx="6" class={cn('cb-ring-full', hue)} style="width: calc(100% - 3px); height: calc(100% - 3px)"></rect>{/if}
      <rect x="1.5" y="1.5" rx="6" pathLength="100" class={cn('cb-ring-track', hue)} style="width: calc(100% - 3px); height: calc(100% - 3px); stroke-dashoffset: {100 - progress * 100}"></rect>
    </svg>
  {/if}
</button>

<style>
  /* A plain tap lets a page scroll from it (a phone); a hold never turns into a pan, which would
     cancel it (pointercancel) as soon as a finger drifts. */
  .cb-tap {
    touch-action: manipulation;
  }
  .cb-hold {
    touch-action: none;
  }
  .cb {
    -webkit-user-select: none;
    user-select: none;
    -webkit-touch-callout: none;
    -webkit-tap-highlight-color: transparent;
  }
  .cb-plate {
    white-space: normal;
  }
  .cb-ring-track,
  .cb-ring-full {
    fill: none;
    stroke: currentColor;
    stroke-width: 3;
  }
  .cb-ring-track {
    stroke-dasharray: 100;
  }
  /* A hold's whole track, at once: a short hold still reads as one. */
  .cb-ring-full {
    opacity: 0.4;
  }
  .cb-armed :global([data-badge]),
  .cb-armed :global(.text-muted-foreground),
  .cb-armed :global(.text-success),
  .cb-armed :global(.text-warning),
  .cb-armed :global(.text-destructive) {
    color: inherit;
  }
  /* A maker frame already outlines the gauge: no second outline over it. */
  :global(:root[data-maker]) .cb-overlay:not(.cb-armed-overlay) {
    border-color: transparent;
  }
</style>
