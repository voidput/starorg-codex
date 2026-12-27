<script lang="ts">
  /**
   * One big readout of the Live cockpit: label, a large mono value and a 10px bar
   * (docs/user-guide.md#live-telemetry). Each gauge keeps its own hue, so hull, shields and
   * the fuels are told apart at a glance; under the threshold it says so with a "LOW" tag and
   * a red outline, never by colour alone and never by swapping the bar's hue. On a tall page
   * (portrait window, the screen's `tele` container under 860px) the number and bar are larger.
   * With the ship maker theme on, its frame is the maker's (`maker-frame`, `pos`); the LOW
   * outline stays red.
   * `control` (the Shields gauge): with the cockpit's buttons on, the gauge presses that switch
   * (CockpitButton.svelte over it: an accent outline and a corner badge with the switch word;
   * Shields: a tap switches on, a 0.6 s hold switches off). The meter stays outside the button.
   * Damage (Hull and Shields, lib/cockpit/damageFlash.ts): `loss` is the part just lost, drawn as
   * a red segment over the bar that fades in 0.5 s (each new `lossN` once), at least 6px wide so
   * a 3 point hit reads on a 10px bar in a short window, with a brief red glow around the bar
   * (a box-shadow: nothing moves); `flicker` rising blinks the bar 3 times (6 steps of 170 ms,
   * under 3 flashes a second), and `critical` (the hull under 25 %, held until 30 %) turns the
   * bar's fill red while it holds: the one case where the bar's own hue gives way, with the LOW
   * tag and outline already there. Under reduced motion: the colour only, no segment, no glow,
   * no blink.
   * A gauge that mounts with counters already up plays nothing.
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CockpitButton from '@/components/telemetry/controls/CockpitButton.svelte';
  import type { CockpitControl } from '@/lib/cockpit/cockpitControls';
  import { cockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { FLICKER_STEP_MS, HULL_FLICKERS, type DamageLoss } from '@/lib/cockpit/damageFlash';
  import { untrack } from 'svelte';
  import { barScale, isLow } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  type Hue = 'primary' | 'em4' | 'accent-2' | 'success' | 'info';

  let {
    label,
    value,
    text,
    low,
    size = 'lg',
    hue = 'primary',
    pos = 'center',
    control = null,
    loss = null,
    lossN = 0,
    flicker = 0,
    critical = false,
  }: {
    label: string;
    /** 0..1, null when the build does not send it. */
    value: number | null;
    /** The value as shown (`82%`, `—`). */
    text: string;
    /** Below this (0..1) it shows LOW. */
    low: number;
    size?: 'lg' | 'xl';
    /** The bar's fixed colour (a token of app.css). */
    hue?: Hue;
    /** Where it sits in the cockpit, for the ship maker frame (styles/maker-borders.css). */
    pos?: 'left' | 'center' | 'right';
    /** The switch this gauge presses while the cockpit's buttons are on; null: none. */
    control?: CockpitControl | null;
    /** The part just lost (0..1), drawn while `lossN` is newer than at mount. */
    loss?: DamageLoss | null;
    lossN?: number;
    /** Rises with each blink to play (the hull turning critical). */
    flicker?: number;
    /** The fill in the critical colour (the hull under 25 %). */
    critical?: boolean;
  } = $props();

  // Counters as they were at mount: only newer ones play.
  const lossAtMount = untrack(() => lossN);
  const flickerAtMount = untrack(() => flicker);
  const lossShown = $derived(loss && lossN > lossAtMount ? loss : null);
  let barEl = $state<HTMLDivElement | null>(null);
  $effect(() => {
    const f = flicker;
    if (f <= flickerAtMount || !barEl || typeof barEl.animate !== 'function') return;
    if (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const a = barEl.animate([{ opacity: 1 }, { opacity: 1, offset: 0.499 }, { opacity: 0.35, offset: 0.5 }, { opacity: 0.35 }], { duration: FLICKER_STEP_MS * 2, iterations: HULL_FLICKERS / 2 });
    return () => a.cancel();
  });

  const cp = cockpitPress();
  const pressable = $derived(!!control && !!cp?.shows(control));

  const bar: Record<Hue, string> = { primary: 'bg-primary', em4: 'bg-em4', 'accent-2': 'bg-accent-2', success: 'bg-success', info: 'bg-info' };
  const isLowNow = $derived(isLow(value, low));
  const now = $derived(value === null ? undefined : Math.round(value * 100));
</script>

<div class={cn('maker-frame @container/gauge grid min-w-0 gap-1.5 rounded-lg border px-3 py-2.5', isLowNow ? 'border-destructive' : 'border-border', pressable && 'relative')} data-maker-pos={pos} data-low={isLowNow || undefined}>
  <!-- One header height in every card (a pressable one's badge, a LOW tag), so cards in a row line up. -->
  <div class={cn('flex min-h-5 flex-wrap items-center gap-x-2 gap-y-1', pressable && 'pr-32 @max-[15rem]/gauge:pr-16')}>
    <span class="gauge-label text-muted-foreground text-[12px] font-medium">{label}</span>
    {#if isLowNow}
      <span class="gauge-low border-destructive/50 text-destructive inline-flex items-center gap-1 rounded-full border px-1.5 text-[10.5px] font-semibold tracking-wide">
        <TriangleAlert class="size-3" aria-hidden="true" />LOW
      </span>
    {/if}
  </div>
  <span class={cn('gauge-value mono inline-block min-w-[4ch] leading-none font-semibold break-words', size === 'xl' ? 'gauge-xl text-[32px]' : 'text-[28px]')}>{text}</span>
  <div class="relative">
    <div bind:this={barEl} class="gauge-bar bg-muted/80 relative h-2.5 overflow-hidden rounded-sm shadow-[inset_0_1px_2px_rgba(0,0,0,0.45)]" data-critical={critical || undefined} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={now} aria-valuetext={isLowNow ? `${text}, low` : text}>
      <div class={cn('meter-fill shadow-[inset_-2px_0_0_rgba(255,255,255,0.85)]', critical ? 'bg-destructive' : bar[hue])} style="transform: scaleX({barScale(value)})"></div>
      {#if lossShown}
        {#key lossN}<div class="gauge-lost bg-destructive absolute inset-y-0" style="left: min({lossShown.to * 100}%, 100% - 6px); width: max({(lossShown.from - lossShown.to) * 100}%, 6px)" aria-hidden="true" data-lost></div>{/key}
      {/if}
    </div>
    <!-- The hit's glow: a ring around the bar, drawn once, that fades with the segment (opacity only: nothing is painted again). -->
    {#if lossShown}{#key lossN}<span class="gauge-ring" aria-hidden="true"></span>{/key}{/if}
  </div>
  {#if pressable && control}<CockpitButton {control} look="overlay" label="{label} switch" />{/if}
</div>

<style>
  /* The part just lost: bright, then gone in 0.5 s (once; nothing loops). */
  .gauge-lost {
    opacity: 0;
    animation: gauge-lost 500ms linear 1 both;
  }
  .gauge-ring {
    position: absolute;
    inset: -1px;
    border-radius: 9999px;
    pointer-events: none;
    box-shadow:
      0 0 0 1px var(--color-destructive),
      0 0 8px 1px color-mix(in srgb, var(--color-destructive) 70%, transparent);
    opacity: 0;
    animation: gauge-lost 500ms linear 1 both;
  }
  @keyframes gauge-lost {
    0% {
      opacity: 1;
    }
    35% {
      opacity: 0.9;
    }
    100% {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .gauge-lost {
      display: none;
    }
    .gauge-ring {
      display: none;
    }
  }
  @media (orientation: portrait) {
    @container tele (max-width: 859.98px) {
      .gauge-value {
        font-size: 40px;
      }
      .gauge-value.gauge-xl {
        font-size: 48px;
      }
      .gauge-bar {
        height: 0.875rem;
      }
    }
  }
</style>
