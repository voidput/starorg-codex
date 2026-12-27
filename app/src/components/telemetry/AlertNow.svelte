<script lang="ts">
  /**
   * The alert that just fired, in words (lib/alertFrame.ts `nextNow`): one line at the top of a
   * display, of a phone's open screen and of the Cockpit view's full window, beside the edge frame
   * (AlertFrame.svelte) and from the same alert, so Notifications, the rules' switches and
   * sound-only events decide for both. Severity as an icon and a word.
   *
   * It must not cost a press: only its X takes taps, never while a finger is down and not in its
   * first 0.4 s; a tap on the rest goes to the key under it. Nothing else moves for it: it lies
   * over the page. Each new alert drops in 8 px and fades in (lib/motion.ts, transform and opacity;
   * at once under reduce motion); it goes at once, so two never stand side by side.
   */
  import { untrack } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import X from '@lucide/svelte/icons/x';
  import { NOW_TAP_AFTER_MS, SEVERITY_WORD, nextNow, type NowFire, type NowShown } from '@/lib/alertFrame';
  import { cn } from '@/lib/utils';
  import { slide } from '@/lib/motion';

  let { fire }: { fire: NowFire | null } = $props();

  let shown = $state<NowShown | null>(null);
  const seq = $derived(fire?.seq ?? 0);
  $effect(() => {
    if (!seq) return;
    untrack(() => (shown = nextNow(shown, fire, Date.now())));
  });
  const until = $derived(shown?.until ?? 0);
  $effect(() => {
    if (!until) return;
    const t = setTimeout(() => {
      if (shown?.until === until) shown = null;
    }, Math.max(0, until - Date.now()));
    return () => clearTimeout(t);
  });

  /** Pointers down anywhere, and whether the X takes taps yet. */
  let down = $state(0);
  let settled = $state(false);
  const showing = $derived(shown?.seq ?? 0);
  $effect(() => {
    settled = false;
    if (!showing || down > 0) return;
    const t = setTimeout(() => (settled = true), NOW_TAP_AFTER_MS);
    return () => clearTimeout(t);
  });
  const ids = new Set<number>();
  const press = (e: PointerEvent) => {
    // A press on the X itself is a tap on it, not on something under it.
    if (e.target instanceof Element && e.target.closest('[data-alert-close]')) return;
    ids.add(e.pointerId);
    down = ids.size;
  };
  const lift = (e: PointerEvent) => {
    ids.delete(e.pointerId);
    down = ids.size;
  };

  const ICON = { critical: CircleAlert, warn: TriangleAlert, info: Info } as const;
  const TONE = { critical: 'border-destructive', warn: 'border-warning', info: 'border-info' } as const;
  const INK = { critical: 'text-destructive', warn: 'text-warning', info: 'text-info' } as const;
</script>

<svelte:window onpointerdowncapture={press} onpointerupcapture={lift} onpointercancelcapture={lift} />

<div class="pointer-events-none fixed inset-x-0 top-0 z-[45] flex justify-center px-3 pt-[max(8px,env(safe-area-inset-top))]" role="region" aria-label="Alert now" aria-live={shown?.severity === 'critical' ? 'assertive' : 'polite'}>
  {#if shown}
    {const Icon = $derived(ICON[shown.severity])}
    {#key showing}
    <div data-alert-now={shown.severity} in:slide={{ y: -8 }} class={cn('bg-popover text-popover-foreground flex max-w-[min(560px,100%)] min-w-0 items-center gap-2.5 rounded-lg border-2 pl-3 text-left text-[15px] leading-tight shadow-lg', TONE[shown.severity])}>
      <Icon class={cn('size-5 shrink-0', INK[shown.severity])} aria-hidden="true" />
      <span class="line-clamp-2 min-w-0 [overflow-wrap:anywhere]"><span class="font-semibold">{SEVERITY_WORD[shown.severity]}:</span> {shown.text}</span>
      <button type="button" data-alert-close aria-label="Close" class={cn('focus-visible:ring-ring grid size-11 shrink-0 place-items-center rounded-md outline-none focus-visible:ring-2', settled && 'pointer-events-auto')} onclick={() => (shown = null)}>
        <X class="text-muted-foreground size-4" aria-hidden="true" />
      </button>
    </div>
    {/key}
  {/if}
</div>
