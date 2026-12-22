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
   */
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CockpitButton from '@/components/telemetry/controls/CockpitButton.svelte';
  import type { CockpitControl } from '@/lib/cockpit/cockpitControls';
  import { cockpitPress } from '@/lib/cockpit/cockpitPress.svelte';
  import { barWidth, isLow } from '@/lib/telemetry';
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
  } = $props();

  const cp = cockpitPress();
  const pressable = $derived(!!control && !!cp?.shows(control));

  const bar: Record<Hue, string> = { primary: 'bg-primary', em4: 'bg-em4', 'accent-2': 'bg-accent-2', success: 'bg-success', info: 'bg-info' };
  const isLowNow = $derived(isLow(value, low));
  const now = $derived(value === null ? undefined : Math.round(value * 100));
</script>

<div class={cn('maker-frame @container/gauge grid min-w-0 gap-1.5 rounded-lg border px-3 py-2.5', isLowNow ? 'border-destructive' : 'border-border', pressable && 'relative')} data-maker-pos={pos} data-low={isLowNow || undefined}>
  <!-- One header height in every card (a pressable one's badge, a LOW tag), so cards in a row line up. -->
  <div class={cn('flex min-h-5 flex-wrap items-center gap-x-2 gap-y-1', pressable && 'pr-32 @max-[15rem]/gauge:pr-16')}>
    <span class="text-muted-foreground text-[12px] font-medium">{label}</span>
    {#if isLowNow}
      <span class="gauge-low border-destructive/50 text-destructive inline-flex items-center gap-1 rounded-full border px-1.5 text-[10.5px] font-semibold tracking-wide">
        <TriangleAlert class="size-3" aria-hidden="true" />LOW
      </span>
    {/if}
  </div>
  <span class={cn('gauge-value mono inline-block min-w-[4ch] leading-none font-semibold break-words', size === 'xl' ? 'gauge-xl text-[32px]' : 'text-[28px]')}>{text}</span>
  <div class="gauge-bar bg-muted h-2.5 overflow-hidden rounded-full" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={now} aria-valuetext={isLowNow ? `${text}, low` : text}>
    <div class={cn('h-full rounded-full transition-[width] duration-100', bar[hue])} style="width: {barWidth(value)}"></div>
  </div>
  {#if pressable && control}<CockpitButton {control} look="overlay" label="{label} switch" />{/if}
</div>

<style>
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
