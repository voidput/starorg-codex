<script lang="ts">
  /** Home: the other game channels, each with its state, build, last apply, the one step it needs (Re-apply / Set up) and a switch. */
  import RotateCw from '@lucide/svelte/icons/rotate-cw';
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { Button } from '@/components/ui/button';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import ApplyStatusPill from '@/components/shell/ApplyStatusPill.svelte';
  import type { ChannelSummary } from '@/lib/contract/types';
  import { otherAction, whenText } from '@/lib/home';
  import { buildText } from '@/lib/format';
  import { blockedReason } from '@/lib/messages';

  let {
    others,
    busy = false,
    onswitch,
    onapply,
    onsetup,
  }: {
    others: ChannelSummary[];
    /** A job is running: no writes. */
    busy?: boolean;
    onswitch: (name: string) => void;
    onapply: (name: string) => void;
    onsetup: (name: string) => void;
  } = $props();
</script>

<section class="bg-card rounded-lg border" aria-labelledby="others-title">
  <h2 id="others-title" class="eyebrow text-muted-foreground px-4 pt-3.5 pb-2.5">Other channels</h2>
  <ul class="divide-y border-t">
    {#each others as o (o.channel)}
      {@const act = otherAction(o)}
      {@const why = blockedReason(o, busy)}
      <li class="flex flex-wrap items-center gap-x-3 gap-y-2 px-4 py-3">
        <div class="min-w-0 flex-[1_1_200px]">
          <div class="flex flex-wrap items-center gap-2">
            <span class="flex items-center gap-2 font-semibold whitespace-nowrap"><ChannelBadge channel={o.channel} variant="swatch" />{o.channel}</span>
            <ApplyStatusPill channel={o} class="h-6 px-2 text-[11.5px]" />
          </div>
          <p class="text-muted-foreground mt-0.5 flex flex-wrap gap-x-1.5 text-[12px]">
            <span class="mono whitespace-nowrap">{buildText(o.build)}</span>
            <span class="whitespace-nowrap">{'· '}{o.last_apply ? `Applied ${whenText(o.last_apply.time)}` : 'Never applied'}</span>
          </p>
        </div>
        <div class="ml-auto flex shrink-0 items-center gap-1.5">
          {#if act?.action === 'apply'}
            <Button variant="outline" size="sm" disabled={!!why} title={why ?? undefined} aria-label={`Re-apply to ${o.channel}`} onclick={() => onapply(o.channel)}><RotateCw aria-hidden="true" /> {act.label}</Button>
          {:else if act?.action === 'setup'}
            <Button variant="outline" size="sm" aria-label={`Set up ${o.channel}`} onclick={() => onsetup(o.channel)}><Wand aria-hidden="true" /> {act.label}</Button>
          {/if}
          <Button variant="ghost" size="sm" onclick={() => onswitch(o.channel)}>Switch to {o.channel}</Button>
        </div>
      </li>
    {/each}
  </ul>
</section>
