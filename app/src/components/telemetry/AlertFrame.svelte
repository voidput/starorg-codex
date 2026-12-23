<script lang="ts">
  /**
   * The alert edge frame (lib/alertFrame.ts has the rules): a 5 px border inset round the whole
   * window in the colour of the alert that fired (critical, warning, info: the app's status
   * tokens), with a 2 px line inside it, as the telemetry tile of the touch-display widgets draws
   * it. It blinks a few times (critical 8 steps of 200 ms, warning 4, info 2: full colour, then
   * 35 %, a step each), holds still at 80 % until its time is up (6, 5, 4 s) and goes; under
   * `prefers-reduced-motion` it shows steady for that time. A restart inside a blink's 400 ms
   * waits for the next slot (`--af-delay`, lib/alertFrame.ts), so never more than 3 bright starts
   * a second. Above the page, below dialogs and toasts (z-40), out of the flow (fixed), never
   * taking a touch (`pointer-events: none`) and hidden from assistive tech: the alert's banner
   * or toast says it in words. Mounted on the display window (DisplayApp.svelte, from the alert
   * store's `fire`) and LAN view's paired page (RemoteApp.svelte, from its banners' alerts).
   *
   * Contrast: the hold is 80 % of the colour, 3.5:1 or more against the page and the card in the
   * light, dark and OLED themes (the ship maker themes keep these tokens at the root); at 65 %
   * (the tile's) light warning and info fell under 3:1. The 35 % dim step is only ever 200 ms
   * between full-colour steps, there to be seen as a blink.
   */
  import { untrack } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import type { AlertSeverity } from '@/lib/contract/telemetry';
  import { frameMotion, nextFrame, type FrameFire, type FrameShown } from '@/lib/alertFrame';

  let { fire }: { fire: FrameFire | null } = $props();

  const reduced = new MediaQuery('(prefers-reduced-motion: reduce)');
  let shown = $state<FrameShown | null>(null);

  // A new fire (its `seq`, a primitive): show it, or keep a more severe frame.
  const seq = $derived(fire?.seq ?? 0);
  $effect(() => {
    if (!seq) return;
    untrack(() => (shown = nextFrame(shown, fire, Date.now())));
  });
  // Gone when its time is up.
  const until = $derived(shown?.until ?? 0);
  $effect(() => {
    if (!until) return;
    // This frame's time is up: gone, whatever the clock reads now (a timer can fire a little
    // early); a newer frame (another `until`) has its own timer.
    const t = setTimeout(() => {
      if (shown?.until === until) shown = null;
    }, Math.max(0, until - Date.now()));
    return () => clearTimeout(t);
  });

  const COLOUR: Record<AlertSeverity, string> = { critical: 'var(--color-destructive)', warn: 'var(--color-warning)', info: 'var(--color-info)' };
  const motion = $derived(shown ? frameMotion(shown.severity, reduced.current) : null);
</script>

{#if shown && motion}
  {#key shown.seq}
    <div class="af" data-severity={shown.severity} data-pulses={motion.pulses} style="--af-c: {COLOUR[shown.severity]}; --af-n: {motion.pulses / 2}; --af-cycle: {motion.stepMs * 2}ms; --af-delay: {shown.delayMs}ms" aria-hidden="true"></div>
  {/key}
{/if}

<style>
  .af {
    position: fixed;
    inset: 0;
    z-index: 40;
    pointer-events: none;
    border: 5px solid var(--af-c);
    box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--af-c) 30%, transparent);
    opacity: 0.8;
  }
  /* Bright then dim (35 %), one step each, `--af-n` times (half the steps), after `--af-delay`;
     then it holds at 80 %. None: steady at full colour. */
  .af[data-pulses='0'] {
    opacity: 1;
  }
  .af:not([data-pulses='0']) {
    animation: af-blink var(--af-cycle) linear var(--af-delay) var(--af-n);
  }
  @keyframes af-blink {
    0%,
    49.9% {
      opacity: 1;
    }
    50%,
    100% {
      opacity: 0.35;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .af {
      animation: none !important;
      opacity: 1;
    }
  }
</style>
