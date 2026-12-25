<script lang="ts">
  /**
   * "I own this": marks the blueprint as owned by hand for one character, on the page's channel
   * (for one whose game log is gone). One character: the button names it; several: a menu of
   * them; none: disabled, with the reason in words. No confirmation: the toast has Undo.
   */
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { DropdownMenu } from 'bits-ui';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import { Button, buttonVariants } from '@/components/ui/button';
  import { markable, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';

  let { ctx, row: r }: { ctx: FinderCtx; row: BlueprintRow } = $props();
  const m = $derived(markable(ctx.data, r, ctx.channel, ctx.chars));
  const uid = $props.id();
  const mark = (who: string) => ctx.setOwned?.(r.key, who, true, ctx.channel);
</script>

{#if ctx.setOwned && m.why}
  <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
    <Button variant="outline" size="sm" disabled aria-describedby="{uid}-why"><Check aria-hidden="true" /> I own this</Button>
    <span id="{uid}-why" class="text-muted-foreground text-[12px]">{m.why}</span>
  </div>
{:else if ctx.setOwned && m.who.length === 1}
  {@const who = m.who[0]!}
  <Button variant="outline" size="sm" class="h-auto min-h-7 w-fit max-w-full py-1 whitespace-normal" data-own-mark onclick={() => mark(who)}>
    <Check aria-hidden="true" /> I own this
    <span class="text-muted-foreground text-left font-normal">Mark as owned by {ctx.charName(who)}{ctx.scopeAll ? ` on ${ctx.channel}` : ''}</span>
  </Button>
{:else if ctx.setOwned && m.who.length}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger class={buttonVariants({ variant: 'outline', size: 'sm', class: 'w-fit' })} data-own-mark>
      <Check aria-hidden="true" /> I own this <ChevronDown class="text-muted-foreground" aria-hidden="true" />
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content class="bg-popover text-popover-foreground border-input z-50 min-w-56 rounded-lg border p-1 shadow-xl outline-none" align="start" sideOffset={6}>
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class="text-muted-foreground flex items-center gap-1.5 px-2.5 pt-1.5 pb-1 text-[11.5px]">Mark as owned on <ChannelBadge channel={ctx.channel} /> by</DropdownMenu.GroupHeading>
          {#each m.who as who (who)}
            <DropdownMenu.Item class="data-highlighted:bg-accent flex w-full cursor-default items-center rounded-md px-2.5 py-1.5 text-left text-[12.5px] outline-none select-none" onSelect={() => mark(who)}>{ctx.charName(who)}</DropdownMenu.Item>
          {/each}
        </DropdownMenu.Group>
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
{/if}
