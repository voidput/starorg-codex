<script lang="ts">
  /**
   * A user-made (or built-in) panel drawn from its document (docs/plans/specs/v2-panel-designer.md
   * 3, 4): `elementsFor(panel, values, shape)` decides what shows (rules, stacks, the arrangement
   * for the tile's own shape); each element sits on the panel's 24 by 24 inner grid and is drawn by
   * its own component under ./elements over the app's existing parts.
   *
   * - Values: the window's one signal store (lib/stores/signals.svelte.ts), held while this panel
   *   is mounted; `sample` (a fixed answer, the designer's sample data) replaces it and polls
   *   nothing.
   * - Look: `lookToCssVars` on the wrapper; elements are styled only through those variables
   *   (./customPanel.css). The enumerated tokens (frame, title_at, rail, corner, backdrop, the
   *   variants) are read from the same variables into data attributes, since CSS cannot branch on
   *   a variable's value.
   * - `input`: `view` draws every button as its state lamp; `touch` keeps 44 px targets.
   * - `context` (the Follow context now): outside the panel's `needs`, its `empty` words show
   *   instead of the elements. Unknown (no stream): the elements show, reading NO DATA.
   * - Stale data (no good read for 2 s, or the link says stale) dims the panel and says STALE.
   * - Reduced motion: effects off (`lookToCssVars`) and no transitions.
   */
  import type { FollowPage } from '@/lib/followPage';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { accepts, elementsFor, type DrawElement, type Panel } from '@/lib/designer/panel';
  import { lookToCssVars, type Look } from '@/lib/designer/look';
  import { pressable as canPress, shapeOf, type InputKind } from '@/lib/designer/shapes';
  import { signalDef, type SignalDef } from '@/lib/designer/signals';
  import { isStale, readSignal, toRuleValues, toneFor, type Reading } from '@/lib/designer/values';
  import { signals } from '@/lib/stores/signals.svelte';
  import { cn } from '@/lib/utils';
  import ReadoutElement from './elements/ReadoutElement.svelte';
  import TextElement from './elements/TextElement.svelte';
  import BarElement from './elements/BarElement.svelte';
  import GaugeElement from './elements/GaugeElement.svelte';
  import TapeElement from './elements/TapeElement.svelte';
  import CompassElement from './elements/CompassElement.svelte';
  import LampFace from './elements/LampFace.svelte';
  import LampsElement from './elements/LampsElement.svelte';
  import ShieldElement from './elements/ShieldElement.svelte';
  import SparkElement from './elements/SparkElement.svelte';
  import TimerElement from './elements/TimerElement.svelte';
  import ListElement from './elements/ListElement.svelte';
  import ButtonElement from './elements/ButtonElement.svelte';
  import FrameElement from './elements/FrameElement.svelte';
  import PlaceholderElement from './elements/PlaceholderElement.svelte';
  import './customPanel.css';

  let {
    panel,
    look,
    sample = undefined,
    input = 'pointer',
    context = null,
    preview = false,
    class: klass = '',
  }: {
    panel: Panel;
    look: Look;
    /** A fixed answer instead of the live store (null: NO DATA everywhere). */
    sample?: TelemetrySignals | null;
    input?: InputKind;
    context?: FollowPage | null;
    /** The designer's drawings: buttons drawn in their look, never pressable, no control states read. */
    preview?: boolean;
    class?: string;
  } = $props();

  const uid = $props.id();
  const live = $derived(sample === undefined);
  // A primitive dependency: mounting a live panel holds the poller, unmounting lets it go.
  $effect(() => {
    if (!live) return;
    return signals.hold();
  });

  let reduced = $state(false);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const m = matchMedia('(prefers-reduced-motion: reduce)');
    reduced = m.matches;
    const on = () => (reduced = m.matches);
    m.addEventListener('change', on);
    return () => m.removeEventListener('change', on);
  });

  const values = $derived(live ? signals.latest : (sample ?? null));
  const rule = $derived(live ? signals.rule : toRuleValues(sample ?? null));
  // The store's clock moves with every read (5 Hz); elements read it to the second only, so an
  // unchanged answer redraws a clock or a timer once a second and nothing else.
  const clock = $derived(live ? signals.now : (sample?.at_ms ?? Date.now()));
  const now = $derived(Math.floor(clock / 1000) * 1000);
  const stale = $derived(live ? signals.stale : isStale(sample ?? null, sample ? sample.at_ms : null, sample?.at_ms ?? 0));

  let w = $state(0);
  let h = $state(0);
  const shape = $derived(shapeOf(w, h) ?? undefined);
  const shown = $derived<DrawElement[]>(elementsFor(panel, rule, shape));
  const outside = $derived(!!panel.needs && context !== null && !panel.needs.context.includes(context));

  const vars = $derived(lookToCssVars(look, { reducedMotion: reduced }));
  const style = $derived(Object.entries(vars).map(([k, v]) => `${k}: ${v}`).join('; '));
  const labelPx = $derived(parseInt(vars['--look-label-size'] ?? '14', 10) || 14);
  const valuePx = $derived(parseInt(vars['--look-value-size'] ?? '18', 10) || 18);
  const railCount = $derived(Number(vars['--look-rail-count'] ?? '0') || 0);
  const pressable = $derived(canPress(input));

  /** The element's place on the 24 by 24 grid. */
  const place = (e: DrawElement) => `grid-column: ${e.at[0] + 1} / span ${e.at[2]}; grid-row: ${e.at[1] + 1} / span ${e.at[3]}`;

  type Bound = { r: Reading; def: SignalDef | undefined; wrong: boolean };
  function boundOf(e: DrawElement): Bound {
    if (!('signal' in e)) return { r: { t: 'na' }, def: undefined, wrong: false };
    const def = signalDef(e.signal);
    const kind = e.kind === 'lamp' ? 'lamp_item' : e.kind;
    return { r: readSignal(values, e.signal), def, wrong: !!def && !def.identity && !accepts(kind, def) };
  }
  const items = $derived(shown.map((e, i) => ({ i, e, b: boundOf(e) })));
</script>

<section
  class={cn('cp', klass)}
  {style}
  aria-labelledby="{uid}-title"
  data-frame={vars['--look-frame']}
  data-title-at={vars['--look-title-at']}
  data-rail={vars['--look-rail']}
  data-rail-marks={vars['--look-rail-marks']}
  data-frame-marks={vars['--look-frame-marks']}
  data-edge-double={vars['--look-edge-double']}
  data-corner={vars['--look-corner']}
  data-backdrop={vars['--look-backdrop']}
  data-glow-on={vars['--look-glow-on']}
  data-motion={vars['--look-motion']}
  data-bar={vars['--look-bar-variant']}
  data-gauge={vars['--look-gauge-variant']}
  data-readout={vars['--look-readout-variant']}
  data-lamp={vars['--look-lamp-variant']}
  data-button={vars['--look-button-variant']}
  data-tape={vars['--look-tape-variant']}
  data-input={input}
  data-stale={stale || undefined}
>
  {#if vars['--look-rail'] !== 'off' && railCount > 0}
    <span class="cp-rail" aria-hidden="true">
      {#each Array.from({ length: railCount }, (_, i) => i + 1) as i (i)}<span class="cp-rail-block" style:background="var(--look-rail-{i})"></span>{/each}
    </span>
  {/if}
  <header class="cp-head">
    <h3 id="{uid}-title" class="cp-title">{panel.title ?? panel.name}</h3>
    {#if stale}<span class="cp-stale">STALE</span>{/if}
  </header>
  <div class="cp-body" bind:clientWidth={w} bind:clientHeight={h}>
    {#if outside}
      <p class="cp-empty">{panel.needs?.empty ?? 'Not now'}</p>
    {:else}
      {#each items as { i, e, b } (i)}
        <div class="cp-el" data-kind={e.kind} style={place(e)}>
          {#if e.kind === 'readout'}
            <ReadoutElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} {now} {labelPx} {valuePx} variant={vars['--look-readout-variant'] ?? 'plain'} />
          {:else if e.kind === 'text'}
            <TextElement el={e} />
          {:else if e.kind === 'bar'}
            <BarElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} />
          {:else if e.kind === 'gauge'}
            <GaugeElement el={e} r={b.r} def={b.def} tone={toneFor(b.r, e.tones, b.def)} wrong={b.wrong} variant={vars['--look-gauge-variant'] ?? 'arc'} />
          {:else if e.kind === 'tape'}
            <TapeElement el={e} r={b.r} def={b.def} wrong={b.wrong} variant={vars['--look-tape-variant'] ?? 'ticks'} {labelPx} />
          {:else if e.kind === 'compass'}
            <CompassElement el={e} r={b.r} def={b.def} wrong={b.wrong} />
          {:else if e.kind === 'lamp'}
            <LampFace label={e.label ?? e.signal.split('.').at(-1) ?? ''} icon={e.icon} map={e.map} r={b.r} def={b.def} tone={toneFor(b.r, undefined, b.def)} wrong={b.wrong} />
          {:else if e.kind === 'lamps'}
            <LampsElement el={e} {values} />
          {:else if e.kind === 'shield'}
            <ShieldElement el={e} r={b.r} def={b.def} wrong={b.wrong} />
          {:else if e.kind === 'spark'}
            <SparkElement el={e} wrong={b.wrong || !b.def} />
          {:else if e.kind === 'timer'}
            <TimerElement el={e} r={b.r} def={b.def} wrong={b.wrong} {now} />
          {:else if e.kind === 'list'}
            <ListElement el={e} r={b.r} wrong={b.wrong} {now} />
          {:else if e.kind === 'button'}
            <ButtonElement el={e} {values} pressable={pressable && !preview} {preview} />
          {:else if e.kind === 'frame'}
            <FrameElement el={e} />
          {:else}
            <PlaceholderElement el={e} />
          {/if}
        </div>
      {/each}
    {/if}
  </div>
</section>
