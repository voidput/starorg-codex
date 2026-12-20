<script lang="ts">
  /**
   * The Live cockpit's ten warning lights as the game reports them
   * (`vehicle.state.annunciators`; docs/plans/specs/telemetry-xeon-port.md, package A): each
   * lamp the frame has, in cockpit order, with its state in words (OK, OFF, CAUTION, WARNING),
   * so colour is never the only signal. A flashing lamp says "flashing". Nothing is shown on a
   * build without the block.
   */
  import type { TelemetryLamp } from '@/lib/contract/telemetry';
  import { lampViews } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let { lamps }: { lamps: TelemetryLamp[] | null } = $props();

  const list = $derived(lampViews(lamps));
  const tone = {
    success: 'border-success/40 text-success',
    warning: 'border-warning/50 bg-warning/10 text-warning',
    destructive: 'border-destructive/50 bg-destructive/10 text-destructive',
    muted: 'border-border text-muted-foreground',
  } as const;
</script>

{#if list.length}
  <ul aria-label="Cockpit lights" class="flex flex-wrap gap-1.5">
    {#each list as l (l.key)}
      <li class={cn('inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 text-[12px]', tone[l.tone])}>
        <span class="text-foreground">{l.label}</span>
        <span class={cn('mono text-[11.5px] font-semibold', l.flashing && 'motion-safe:animate-pulse')}>{l.word}{l.flashing ? ' · flashing' : ''}</span>
      </li>
    {/each}
  </ul>
{/if}
