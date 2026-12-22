<script lang="ts">
  /**
   * The cockpit's away body (docs/plans/specs/telemetry-xeon-port.md, package D): while the game
   * is closed, at the main menu or loading, one block in place of the empty on-foot body: the
   * state in words and for how long, the last session's played time and net when known, four
   * long-term numbers (time in the PU, sessions, contracts completed, most flown ship; "unknown"
   * when not known, never 0) and "Open Stats". The texts come from `awayBlock` (lib/usage.ts).
   * Only the title is a live region: the duration changes every 15 s and is not announced.
   */
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import LogOut from '@lucide/svelte/icons/log-out';
  import Monitor from '@lucide/svelte/icons/monitor';
  import { Button } from '@/components/ui/button';
  import { UNKNOWN, type AwayBlock, type AwayKind } from '@/lib/usage';
  import { cn } from '@/lib/utils';

  let { kind, block, onstats }: { kind: Exclude<AwayKind, 'arena'>; block: AwayBlock; onstats?: () => void } = $props();

  const icon = { closed: LogOut, menu: Monitor, loading: LoaderCircle } as const;
  const Icon = $derived(icon[kind]);
</script>

<div class="tactical-grid grid min-h-[200px] items-center gap-5 rounded-[inherit] px-5 py-5 @min-[860px]/tele:grid-cols-[3fr_2fr]">
  <div class="grid content-center justify-items-start gap-2">
    <Icon class={cn('text-muted-foreground size-7', kind === 'loading' && 'motion-safe:animate-spin')} aria-hidden="true" />
    <!-- Only the state is announced: "For 5m 15s" moves every 15 s and would repeat the block. -->
    <div role="status" aria-live="polite"><h2 class="max-w-[40ch] text-[22px] leading-tight font-semibold">{block.title}</h2></div>
    <p class="text-muted-foreground text-[13px]">{block.since ?? 'Since when: unknown'}</p>
    {#if block.last.length}
      <p class="flex flex-wrap gap-x-4 gap-y-0.5 text-[13px]">
        <span class="text-muted-foreground">Last session:</span>
        {#each block.last as i (i.id)}<span><span class="text-muted-foreground">{i.label}</span> <span class="mono font-medium">{i.text}</span></span>{/each}
      </p>
    {/if}
    {#if onstats}
      <Button class="mt-1" variant="outline" onclick={onstats}><ChartColumn aria-hidden="true" />Open Stats</Button>
    {/if}
  </div>
  <dl class="grid grid-cols-1 gap-2 @min-[520px]/tele:grid-cols-2">
    {#each block.totals as i (i.id)}
      <div class="bg-card/70 min-w-0 rounded-md border px-3 py-2">
        <dt class="text-muted-foreground text-[12px]">{i.label}</dt>
        <dd class={cn('mono text-[15px] font-semibold break-words', i.text === UNKNOWN && 'text-muted-foreground font-normal')}>{i.text}</dd>
      </div>
    {/each}
  </dl>
</div>
