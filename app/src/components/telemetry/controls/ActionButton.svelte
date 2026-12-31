<script lang="ts">
  /**
   * A stateful game-action button (docs/plans/specs/telemetry-interactive-cockpit.md, 2.1): one
   * component for the Actions tab, the display's and a device's Actions page and the quick bar.
   * Everything it shows comes from the window's controls store (lib/stores/controls.svelte.ts,
   * `view`): no state of its own.
   *
   * - Text: "Group · STATE" ("Gear · DOWN") where the game confirms the state; an unverified one
   *   the action's own words ("Open doors": why in its title and description, never a mark, and
   *   no lit edge, tone or "on now" from a guessed state); a stateless action its name. Never a
   *   custom label. Where the label alone does not say what a press does, the action is the bold
   *   line and the state the small one ("Lights off", "now ON").
   * - Tones as the Actions tab's chips, never colour alone: caution, warn and crit carry the
   *   warning icon, lit a heavier border and "on" for screen readers (`aria-pressed` in a row),
   *   N/A a dashed border. Dangerous: red outline and "Asks first" on the PC.
   * - A set group (NAV / SCM, the operator modes): a segmented row, the active one lit.
   * - Pending: a ring and `aria-busy`, the predicted state in italics, "Sending…" then
   *   "Waiting…"; the answer's word for 1.5 s (SENT, REFUSED, TOO SOON, No change...). No live
   *   region per button: the window's status line speaks the answer once.
   * - Inert while it cannot be pressed: `aria-disabled` (focus stays), a dashed border, the reason
   *   as readable text on the button (game actions off, game not running, on the PC only, not
   *   available now; the Actions tab says the window's readiness once, in its card).
   * - The raw game name is the tooltip; the shown name is always words (`humanName`, or `text`).
   * - A held key's repeats are dropped (`isKeyRepeat`): one tap is one press. Holding (a hold's
   *   length, arming a dangerous action) is the cockpit's own buttons' (CockpitButton.svelte,
   *   stage 1.5) and the Actions tab's Hold button; here a dangerous action always asks first.
   * - On a panel (`guard`) the risky half of a switch (shields, weapons or G-safe off, doors open or
   *   unlocked: lib/cockpit/offHold.ts) is held 0.6 s, as Shields and G-safe on the Cockpit page and
   *   with the same code (holdPress.svelte.ts): a tap sends nothing and says "Hold to switch off".
   *   What is sent is still one plain press, on the PC and on a device.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { Component, Snippet } from 'svelte';
  import type { TelemetryControlTone } from '@/lib/contract/telemetry';
  import { CONTROL_GROUP_LABEL, humanName } from '@/lib/telemetry';
  import { SET_WORD_OF, setGroupOf, type ButtonCell } from '@/lib/cockpit/controlSets';
  import { isKeyRepeat, type ButtonView } from '@/lib/cockpit/press';
  import { HINT_MS } from '@/lib/cockpit/cockpitPress.svelte';
  import { HoldPress } from '@/lib/cockpit/holdPress.svelte';
  import { onSwipedPage } from '@/lib/cockpit/swipePage';
  import { offHold } from '@/lib/cockpit/offHold';
  import HoldRing from './HoldRing.svelte';
  import { controls } from '@/lib/stores/controls.svelte';
  import { cn } from '@/lib/utils';

  let {
    cell,
    size = 'pad',
    showName = false,
    hold = null,
    text: own = null,
    icon = null,
    face: ownFace = undefined,
    blocked = null,
    guard = null,
    name = null,
    tip = null,
    class: klass = '',
  }: {
    cell: ButtonCell;
    /** `pad`: the Actions page (big touch buttons); `bar`: the quick bar; `tab`: the main window's
     *  Actions tab; `lens`: the on-foot block (the cockpit's lens look: name with its icon at the
     *  top left, the answer under it). */
    size?: 'pad' | 'bar' | 'tab' | 'lens';
    /** Always show the action's own name (the Actions tab lists every variant of a group). */
    showName?: boolean;
    /** The Actions tab's hold length for its Hold button (holdable actions only); null: no Hold. */
    hold?: number | null;
    /** A stateless action's shorter name where its group says the rest (an emote without
     *  "Emote:"); the full name stays the tooltip. A state ("Gear · DOWN") always wins. */
    text?: string | null;
    /** An icon before the name (the on-foot block). */
    icon?: Component<{ class?: string; 'aria-hidden'?: 'true' | boolean }> | null;
    /** The caller's own drawing in place of the text (a designer panel's key); it gets the button's
     *  view and shows the answer, the reason and "Asks first" itself. One action only. */
    face?: Snippet<[ButtonView]>;
    /** Why it must not be pressed now (a panel's own rule); null: only the gate decides. */
    blocked?: string | null;
    /** A panel's key: a risky action is held, not tapped. Asked just before a held press is sent;
     *  false: nothing is sent (the caller says why). Null: every press is a tap. */
    guard?: (() => boolean) | null;
    /** The spoken name when the drawing has none of its own. */
    name?: string | null;
    /** The tooltip in place of the action's id (a panel's key: why it cannot be pressed now). */
    tip?: string | null;
    class?: string;
  } = $props();

  const uid = $props.id();

  const toneClass: Record<TelemetryControlTone, string> = {
    lit: 'border-foreground/60 border-2',
    muted: 'border-border',
    na: 'border-dashed border-border text-muted-foreground',
    warn: 'border-warning/60 text-warning',
    crit: 'border-destructive/60 text-destructive',
    caution: 'border-warning bg-warning/10 text-warning',
  };

  const sizeClass = {
    pad: 'min-h-14 px-2.5 py-1.5 text-[14px]',
    lens: 'min-h-11 justify-items-start rounded-md px-2.5 py-1 text-left text-[14px]',
    bar: 'min-h-11 flex-auto px-3 py-1 text-[14px] whitespace-nowrap',
    tab: 'min-h-9 px-2.5 py-1 text-[13px]',
  } as const;

  /** A held Enter repeats clicks on a focused button: one tap is one press, the repeats go. */
  function noRepeat(e: KeyboardEvent) {
    if (isKeyRepeat(e)) e.preventDefault();
    else hp.free();
  }

  /** A long touch opens no menu (and selects nothing) on a button. */
  const noMenu = (e: Event) => e.preventDefault();

  function press(action: string, el: EventTarget | null, holdMs: number | null = null) {
    if (blocked !== null) return;
    if (el instanceof HTMLElement) controls.opener = el;
    const v = controls.view(action);
    if (v.disabled || v.pending) return;
    controls.tap(action, holdMs);
  }

  /** The action's own name, when it says more than the label does: then it is the bold line
   *  and the state the small one under it ("Lights off", "now ON"). */
  function nameLine(action: string, v: ButtonView): string | null {
    if (!v.state) return null;
    // A set action alone names its target ("Set SCM"), also where every name shows.
    const n = showName && !setGroupOf(action) ? humanName(action) : v.variant;
    return n && n !== v.name ? n : null;
  }

  // ---- held to switch off (panels) --------------------------------------------------------------
  const one = $derived(cell.kind === 'one' ? cell.action : null);
  const does = $derived(guard && one !== null ? offHold(one, controls.index.byAction.get(one)) : null);
  /** Dangerous here: it asks first (or never presses from a device), no second guard on top. */
  const held = $derived(does !== null && !controls.dangerous.includes(one!));
  const inert = $derived.by(() => {
    if (!held) return true;
    const v = controls.view(one!);
    return blocked !== null || !!v.disabled || v.pending;
  });
  let tapped = $state(false);
  let tappedTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => () => {
    if (tappedTimer) clearTimeout(tappedTimer);
  });
  const swiped = onSwipedPage();
  const hp = new HoldPress(() => ({ swiped, mode: 'tap_on_hold_off', off: !held, inert, target: `${one}|${does}|${controls.shipClass}` }), {
    result: ({ send }) => {
      if (!send || !held || inert) return;
      if (send.kind === 'tap') {
        tapped = true;
        if (tappedTimer) clearTimeout(tappedTimer);
        tappedTimer = setTimeout(() => (tapped = false), HINT_MS);
      } else if (guard!()) press(one!, hp.el);
    },
  });
  /** The hold machine has this button: it is held, or the click of its last hold is still due. */
  const ours = $derived(held || hp.hs.owed);
  /** The words of a hold, over the key's face (a small key has no line to spare). */
  const plate = $derived(!held || inert ? null : hp.armed ? `Release to ${does}` : hp.hs.ring || tapped ? `Hold to ${does}` : null);

  const warnTone = (t: TelemetryControlTone) => t === 'caution' || t === 'warn' || t === 'crit';
  /** The second line: the answer's word, else why it is inert, else "Asks first", else while
   *  pending "Sending…" (before the answer) or "Waiting…" (after the OK, for the state to move).
   *  On the Actions tab the window's readiness is said once, in the card, not on every button. */
  function sub(v: ButtonView): { text: string; cls: string } | null {
    if (v.word) return { text: v.word.text, cls: v.word.ok ? 'text-success' : 'text-warning' };
    if (v.disabled && !(size === 'tab' && v.inert === 'ready')) return { text: v.disabled, cls: 'text-foreground/85' };
    // On the pad the cell holds two lines: "Asks first" is the corner mark there (see `face`).
    if (v.dangerous && controls.kind === 'local' && size !== 'pad') return { text: 'Asks first', cls: 'text-destructive' };
    if (v.phase === 'sending') return { text: 'Sending…', cls: 'text-foreground/85' };
    if (v.phase === 'waiting') return { text: 'Waiting…', cls: 'text-foreground/85' };
    if (v.warns) return { text: v.warns, cls: 'text-warning' };
    return null;
  }
  /** The second line's size: never under 12 px (13 px on the big pad buttons). */
  const subSize = $derived(size === 'pad' ? 'text-[max(13px,0.8em)]' : 'text-[max(12px,0.8em)]');
</script>

{#snippet face(v: ButtonView, text: string, now: string | null, Icon: Component<{ class?: string; 'aria-hidden'?: 'true' | boolean }> | null = null)}
  <span class={cn('ab-text inline-flex items-center gap-1 leading-tight [overflow-wrap:anywhere]', !now && v.pending && v.predicted && 'italic', v.disabled && 'opacity-60')}>
    {#if warnTone(v.tone)}<TriangleAlert class="size-[1em] shrink-0" aria-hidden="true" />{:else if Icon}<Icon class="text-muted-foreground size-[1.1em] shrink-0" aria-hidden="true" />{/if}
    <span>{text}</span>
    {#if v.lit}<span class="sr-only">(on now)</span>{/if}
  </span>
  <!-- A variant ("Lights off"): the action is the bold line, the group's state the small one. -->
  {#if now}<span class={cn('text-muted-foreground text-[max(12px,0.8em)] leading-tight font-normal', v.pending && v.predicted && 'italic', v.disabled && 'opacity-70')}>now {now}</span>{/if}
  <!-- No live region here: the window's one status line speaks the answer (ActionsPad, ActionsPanel, QuickBar). -->
  {#if size === 'pad' && v.dangerous && controls.kind === 'local' && !v.word && !v.disabled}
    <span class="text-destructive absolute top-[3px] right-[5px] inline-flex" title="Asks first"><TriangleAlert class="size-3" aria-hidden="true" /><span class="sr-only">Asks first</span></span>
  {/if}
  {#if sub(v)}
    {@const s = sub(v)!}
    <span class={cn('mono leading-tight font-semibold', subSize, s.cls)} data-sub>{s.text}</span>
  {/if}
{/snippet}

{#if cell.kind === 'one'}
  {@const v = controls.view(cell.action)}
  {@const holdable = hold !== null && !!controls.list?.holdable?.includes(cell.action)}
  {@const n = nameLine(cell.action, v)}
  <span class={cn('relative inline-flex min-w-0 items-stretch gap-1', size === 'bar' && 'shrink-0', klass)}>
    <button
      bind:this={hp.el}
      type="button"
      data-action-btn
      data-hold={held || undefined}
      class={cn(
        'ab-btn press bg-card focus-visible:ring-ring/60 relative grid min-w-0 flex-1 content-center justify-items-center gap-0.5 rounded-xl border text-center font-medium outline-none focus-visible:ring-2',
        sizeClass[size],
        toneClass[v.tone],
        v.dangerous && 'border-destructive/70 text-destructive border-2',
        v.warns && 'border-warning border-2',
        v.pending && 'border-primary ring-primary/50 border-2 ring-2 ring-inset',
        v.disabled && 'border-dashed',
      )}
      title={tip ?? (v.note ? `${v.note} (${cell.action})` : cell.action)}
      aria-label={name ?? undefined}
      aria-disabled={v.disabled || v.pending || blocked !== null ? 'true' : undefined}
      aria-busy={v.pending || undefined}
      aria-describedby={[v.note ? `${uid}-note` : null, held ? `${uid}-hold` : null].filter(Boolean).join(' ') || undefined}
      data-action={cell.action}
      onpointerdown={ours ? hp.down : undefined}
      onpointermove={ours ? hp.move : undefined}
      onpointerup={ours ? hp.up : undefined}
      onpointercancel={ours ? hp.pcancel : undefined}
      onlostpointercapture={ours ? hp.lost : undefined}
      onblur={hp.blur}
      onkeydown={held ? hp.key : noRepeat}
      onkeyup={hp.key}
      oncontextmenu={noMenu}
      onclick={(e) => (ours ? hp.click(e) : press(cell.action, e.currentTarget))}
    >
      {#if ownFace}{@render ownFace(v)}{:else}{@render face(v, n ?? (own && !v.state ? own : v.label), n ? v.state : null, icon)}{/if}
      {#if plate}<span class={cn('ab-plate', hp.armed && 'ab-plate-armed')} aria-hidden="true" data-hold-plate>{plate}</span>{/if}
      {#if held && hp.pressing && hp.hs.ring}<HoldRing progress={hp.progress} danger={hp.armed} />{/if}
    </button>
    {#if holdable}
      <button
        type="button"
        class={cn('bg-card focus-visible:ring-ring/60 rounded-xl border px-2.5 font-medium outline-none focus-visible:ring-2', sizeClass[size], v.disabled && 'text-muted-foreground border-dashed')}
        aria-disabled={v.disabled || v.pending ? 'true' : undefined}
        aria-label={`Hold ${humanName(cell.action)} for ${hold} ms`}
        onkeydown={noRepeat}
        onclick={(e) => press(cell.action, e.currentTarget, hold)}>Hold</button
      >
    {/if}
    {#if held}<span id="{uid}-hold" class="sr-only">Hold 0.6 seconds to {does}.</span>{/if}
    {#if v.note}<span id="{uid}-note" class="sr-only">{v.note}</span>{/if}
  </span>
{:else}
  {@const first = controls.view(cell.actions[0]!)}
  {@const groupName = CONTROL_GROUP_LABEL[cell.group] ?? humanName(cell.group)}
  <div class={cn('ab-row relative grid min-w-0 gap-1', klass)} role="group" aria-label={first.state ? `${groupName} · ${first.state}` : groupName}>
    {#if size !== 'bar'}
      <span class="ab-caption text-muted-foreground text-[12px] leading-tight">{groupName}{first.state ? ` · ${first.state}` : ''}</span>
    {/if}
    <span class="ab-segs flex min-w-0 items-stretch gap-1">
      {#each cell.actions as a (a)}
        {@const v = controls.view(a)}
        <button
          type="button"
          data-action-btn
          class={cn(
            'ab-btn press bg-card focus-visible:ring-ring/60 relative grid min-w-0 flex-1 content-center justify-items-center gap-0.5 rounded-xl border text-center font-medium outline-none focus-visible:ring-2',
            sizeClass[size],
            v.lit ? 'border-foreground/70 bg-foreground/10 border-2' : v.tone === 'na' ? toneClass.na : 'border-border',
            v.dangerous && 'border-destructive/70 text-destructive border-2',
            v.pending && 'border-primary ring-primary/50 border-2 ring-2 ring-inset',
            v.disabled && 'border-dashed',
          )}
          aria-pressed={v.unverified && v.state === null ? undefined : v.lit}
          aria-disabled={v.disabled || v.pending ? 'true' : undefined}
          aria-busy={v.pending || undefined}
          title={v.note ? `${v.note} (${a})` : a}
          data-action={a}
          onkeydown={noRepeat}
          oncontextmenu={noMenu}
          onclick={(e) => press(a, e.currentTarget)}
        >
          <!-- aria-pressed says "on" here: no "(on now)" as well. -->
          {@render face({ ...v, unverified: false, lit: false }, SET_WORD_OF[a] ?? humanName(a), null)}
        </button>
      {/each}
    </span>
  </div>
{/if}

<style>
  /* A tap that does not move always presses; a drag scrolls the page (never sideways out of it:
     the display's pages strip takes a sideways swipe). */
  :global(.ab-btn) {
    touch-action: manipulation;
    -webkit-user-select: none;
    user-select: none;
    -webkit-touch-callout: none;
  }
  /* Held: a drifting finger never becomes a scroll or a page swipe. */
  :global(.ab-btn[data-hold]) {
    touch-action: none;
  }
  .ab-plate {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    padding: 0 6px;
    text-align: center;
    white-space: normal;
    font-size: 12px;
    line-height: 1.15;
    font-weight: 700;
    color: var(--look-text, var(--color-foreground));
    background: var(--look-surface, var(--color-card));
  }
  .ab-plate-armed {
    color: var(--color-background);
    background: var(--color-destructive);
  }
  @media (prefers-reduced-motion: reduce) {
    .ab-btn {
      transition: none;
    }
  }
</style>
