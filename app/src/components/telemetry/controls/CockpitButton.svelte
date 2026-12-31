<script lang="ts">
  /**
   * The cockpit's one press surface (docs/plans/specs/telemetry-interactive-cockpit.md, stage
   * 1.5): a lamp lens, the Shields gauge, a pill, a readout cell, a NAV / SCM segment or an inline
   * "Turn on" presses its game action directly. What it presses and whether it can come from the
   * cockpit (lib/cockpit/cockpitPress.svelte.ts); the press itself from the hold machine
   * (lib/cockpit/hold.ts, fed by lib/cockpit/holdPress.svelte.ts): a tap; a holdable action sends how long it was held (10 s at most); a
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
   * becomes a scroll or a page swipe; a plain tap (`cb-tap`) keeps `manipulation`. On a page that
   * swipes (lib/cockpit/swipePage.ts) a touch that travels before its hold is ready sends nothing.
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
  import type { Snippet } from 'svelte';
  import Power from '@lucide/svelte/icons/power';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { holdLine, type HoldMode } from '@/lib/cockpit/hold';
  import { HoldPress } from '@/lib/cockpit/holdPress.svelte';
  import { onSwipedPage } from '@/lib/cockpit/swipePage';
  import HoldRing from './HoldRing.svelte';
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

  /** What the press pressed (its choice at pointer or key down): the release sends only that. */
  let pin: { tap: string | null; off: string | null } | null = null;
  const swiped = onSwipedPage();
  const hp = new HoldPress(() => ({ swiped, mode, inert, target: `${v.choice.tap}|${v.choice.off}|${controls.shipClass}` }), {
    begin: () => (pin = { tap: v.choice.tap, off: v.choice.off }),
    result: (r) => {
      if (r.note) cp.note(r.note, control);
      if (!r.send) return;
      const send = tapOnly && r.send.kind === 'click' ? { kind: 'tap' as const } : r.send;
      cp.press(control, send, hp.el, r.send.kind === 'click' ? null : pin);
    },
  });
  const hs = $derived(hp.hs);
  const pressing = $derived(hp.pressing);
  const armed = $derived(hp.armed);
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
      const secs = holdLine(hs, hp.now)?.match(/(\d+\.\d) s/)?.[1] ?? '';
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
      const line = holdLine(hs, hp.now);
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
  bind:this={hp.el}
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
  onpointerdown={hp.down}
  onpointermove={hp.move}
  onpointerup={hp.up}
  onpointercancel={hp.pcancel}
  onlostpointercapture={hp.lost}
  onblur={hp.blur}
  onkeydown={hp.key}
  onkeyup={hp.key}
  onclick={hp.click}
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
    <HoldRing progress={hp.progress} danger={armed || mode === 'arm'} full={mode === 'holdable'} />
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
