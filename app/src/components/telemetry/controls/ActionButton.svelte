<script lang="ts">
  /**
   * A stateful game-action button (docs/plans/specs/telemetry-interactive-cockpit.md, 2.1): one
   * component for the Actions tab, the display's and a device's Actions page and the quick bar.
   * Everything it shows comes from the window's controls store (lib/stores/controls.svelte.ts,
   * `view`): no state of its own.
   *
   * - Text: "Group · STATE" ("Gear · DOWN"), "?" after an unverified state; a stateless action
   *   its name. Never a custom label or icon. The action's own name under it when the label
   *   alone does not say what a press does ("Lights on").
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
   * - A held key's repeats are dropped (`isKeyRepeat`): one tap is one press. Holding (a hold's
   *   length, arming a dangerous action) is the cockpit's own buttons' (CockpitButton.svelte,
   *   stage 1.5) and the Actions tab's Hold button; here a dangerous action always asks first.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { TelemetryControlTone } from '@/lib/contract/telemetry';
  import { CONTROL_GROUP_LABEL, humanName } from '@/lib/telemetry';
  import { SET_WORD_OF, setGroupOf, type ButtonCell } from '@/lib/cockpit/controlSets';
  import { isKeyRepeat, type ButtonView } from '@/lib/cockpit/press';
  import { controls } from '@/lib/stores/controls.svelte';
  import { cn } from '@/lib/utils';

  let {
    cell,
    size = 'pad',
    showName = false,
    hold = null,
    class: klass = '',
  }: {
    cell: ButtonCell;
    /** `pad`: the Actions page (big touch buttons); `bar`: the quick bar; `tab`: the main window's Actions tab. */
    size?: 'pad' | 'bar' | 'tab';
    /** Always show the action's own name (the Actions tab lists every variant of a group). */
    showName?: boolean;
    /** The Actions tab's hold length for its Hold button (holdable actions only); null: no Hold. */
    hold?: number | null;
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
    pad: 'min-h-16 px-3 py-2 text-[16px]',
    bar: 'min-h-11 px-3 py-1 text-[14px] whitespace-nowrap',
    tab: 'min-h-9 px-2.5 py-1 text-[13px]',
  } as const;

  /** A held Enter repeats clicks on a focused button: one tap is one press, the repeats go. */
  function noRepeat(e: KeyboardEvent) {
    if (isKeyRepeat(e)) e.preventDefault();
  }

  function press(action: string, e: MouseEvent, holdMs: number | null = null) {
    if (e.currentTarget instanceof HTMLElement) controls.opener = e.currentTarget;
    const v = controls.view(action);
    if (v.disabled || v.pending) return;
    controls.tap(action, holdMs);
  }

  /** The action's own name above the label, when it says more than the label does. */
  function nameLine(action: string, v: ButtonView): string | null {
    if (!v.state) return null;
    // A set action alone names its target ("Set SCM"), also where every name shows.
    const n = showName && !setGroupOf(action) ? humanName(action) : v.variant;
    return n && n !== v.name ? n : null;
  }

  const warnTone = (t: TelemetryControlTone) => t === 'caution' || t === 'warn' || t === 'crit';
  /** The second line: the answer's word, else why it is inert, else "Asks first", else while
   *  pending "Sending…" (before the answer) or "Waiting…" (after the OK, for the state to move).
   *  On the Actions tab the window's readiness is said once, in the card, not on every button. */
  function sub(v: ButtonView): { text: string; cls: string } | null {
    if (v.word) return { text: v.word.text, cls: v.word.ok ? 'text-success' : 'text-warning' };
    if (v.disabled && !(size === 'tab' && v.inert === 'ready')) return { text: v.disabled, cls: 'text-foreground/85' };
    if (v.dangerous && controls.kind === 'local') return { text: 'Asks first', cls: 'text-destructive' };
    if (v.phase === 'sending') return { text: 'Sending…', cls: 'text-foreground/85' };
    if (v.phase === 'waiting') return { text: 'Waiting…', cls: 'text-foreground/85' };
    return null;
  }
  /** The second line's size: never under 12 px (13 px on the big pad buttons). */
  const subSize = $derived(size === 'pad' ? 'text-[max(13px,0.8em)]' : 'text-[max(12px,0.8em)]');
</script>

{#snippet face(v: ButtonView, text: string, name: string | null)}
  {#if name}<span class={cn('text-muted-foreground text-[0.8em] leading-tight font-normal [overflow-wrap:anywhere]', v.disabled && 'opacity-70')}>{name}</span>{/if}
  <span class={cn('inline-flex items-center gap-1 leading-tight [overflow-wrap:anywhere]', v.pending && v.predicted && 'italic', v.disabled && 'opacity-60')}>
    {#if warnTone(v.tone)}<TriangleAlert class="size-[1em] shrink-0" aria-hidden="true" />{/if}
    <span>{text}</span>
    {#if v.unverified && v.state}<span class="text-muted-foreground" data-unverified aria-label="(not verified in game)">?</span>{/if}
    {#if v.lit}<span class="sr-only">(on now)</span>{/if}
  </span>
  <!-- No live region here: the window's one status line speaks the answer (ActionsPad, ActionsPanel, QuickBar). -->
  {#if sub(v)}
    {@const s = sub(v)!}
    <span class={cn('mono leading-tight font-semibold', subSize, s.cls)} data-sub>{s.text}</span>
  {/if}
{/snippet}

{#if cell.kind === 'one'}
  {@const v = controls.view(cell.action)}
  {@const holdable = hold !== null && !!controls.list?.holdable?.includes(cell.action)}
  <span class={cn('relative inline-flex min-w-0 items-stretch gap-1', klass)}>
    <button
      type="button"
      data-action-btn
      class={cn(
        'ab-btn bg-card focus-visible:ring-ring/60 relative grid min-w-0 flex-1 content-center justify-items-center gap-0.5 rounded-xl border text-center font-medium outline-none focus-visible:ring-2',
        sizeClass[size],
        toneClass[v.tone],
        v.dangerous && 'border-destructive/70 text-destructive border-2',
        v.pending && 'border-primary ring-primary/50 border-2 ring-2 ring-inset',
        v.disabled && 'border-dashed',
      )}
      title={v.note ?? undefined}
      aria-disabled={v.disabled || v.pending ? 'true' : undefined}
      aria-busy={v.pending || undefined}
      aria-describedby={v.note ? `${uid}-note` : undefined}
      onkeydown={noRepeat}
      onclick={(e) => press(cell.action, e)}
    >
      {@render face(v, v.label, nameLine(cell.action, v))}
    </button>
    {#if holdable}
      <button
        type="button"
        class={cn('bg-card focus-visible:ring-ring/60 rounded-xl border px-2.5 font-medium outline-none focus-visible:ring-2', sizeClass[size], v.disabled && 'text-muted-foreground border-dashed')}
        aria-disabled={v.disabled || v.pending ? 'true' : undefined}
        aria-label={`Hold ${humanName(cell.action)} for ${hold} ms`}
        onkeydown={noRepeat}
        onclick={(e) => press(cell.action, e, hold)}>Hold</button
      >
    {/if}
    {#if v.note}<span id="{uid}-note" class="sr-only">{v.note}</span>{/if}
  </span>
{:else}
  {@const first = controls.view(cell.actions[0]!)}
  {@const groupName = CONTROL_GROUP_LABEL[cell.group] ?? humanName(cell.group)}
  <div class={cn('ab-row relative grid min-w-0 gap-1', klass)} role="group" aria-label={first.state ? `${groupName} · ${first.state}` : groupName}>
    {#if size !== 'bar'}
      <span class="text-muted-foreground text-[12px] leading-tight">{groupName}{first.state ? ` · ${first.state}` : ''}{#if first.unverified && first.state}<span data-unverified aria-label="(not verified in game)"> ?</span>{/if}</span>
    {/if}
    <span class="flex min-w-0 items-stretch gap-1">
      {#each cell.actions as a (a)}
        {@const v = controls.view(a)}
        <button
          type="button"
          data-action-btn
          class={cn(
            'ab-btn bg-card focus-visible:ring-ring/60 relative grid min-w-0 flex-1 content-center justify-items-center gap-0.5 rounded-xl border text-center font-medium outline-none focus-visible:ring-2',
            sizeClass[size],
            v.lit ? 'border-foreground/70 bg-foreground/10 border-2' : v.tone === 'na' ? toneClass.na : 'border-border',
            v.dangerous && 'border-destructive/70 text-destructive border-2',
            v.pending && 'border-primary ring-primary/50 border-2 ring-2 ring-inset',
            v.disabled && 'border-dashed',
          )}
          aria-pressed={v.lit}
          aria-disabled={v.disabled || v.pending ? 'true' : undefined}
          aria-busy={v.pending || undefined}
          title={v.note ?? undefined}
          onkeydown={noRepeat}
          onclick={(e) => press(a, e)}
        >
          <!-- aria-pressed says "on" here: no "(on now)" as well. -->
          {@render face({ ...v, unverified: false, lit: false }, SET_WORD_OF[a] ?? humanName(a), null)}
        </button>
      {/each}
    </span>
  </div>
{/if}

<style>
  @media (prefers-reduced-motion: reduce) {
    .ab-btn {
      transition: none;
    }
  }
</style>
