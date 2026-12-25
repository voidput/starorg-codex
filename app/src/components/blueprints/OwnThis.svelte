<script lang="ts">
  /**
   * "I own this": marks the blueprint as owned by hand for one character, on the page's channel
   * (for one whose game log is gone). It sits in the detail's head, seen without scrolling, until
   * a counted character owns the blueprint. `quiet` is the other half, under "Who owns it": once
   * one of them does, a plain link for the characters that do not own it yet.
   * One character: the button names it; several: a menu of them; none: disabled, with the reason
   * in words. No confirmation: the toast has Undo.
   */
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { DropdownMenu } from 'bits-ui';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import { Button, buttonVariants } from '@/components/ui/button';
  import { markable, ownState, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';

  let { ctx, row: r, quiet = false }: { ctx: FinderCtx; row: BlueprintRow; quiet?: boolean } = $props();
  const m = $derived(markable(ctx.data, r, ctx.channel, ctx.chars));
  const show = $derived(!!ctx.setOwned && quiet === (ownState(r, ctx) === 'owned'));
  const uid = $props.id();
  const mark = (who: string) => ctx.setOwned?.(r.key, who, true, ctx.channel);
  const look = $derived(quiet ? ({ variant: 'link', size: 'xs' } as const) : ({ variant: 'outline', size: 'sm' } as const));
</script>

{#if show && m.why}
  {#if !quiet}
    <Button variant="outline" size="sm" disabled aria-describedby="{uid}-why"><Check aria-hidden="true" /> I own this</Button>
    <span id="{uid}-why" class="text-muted-foreground max-w-[34ch] text-[12px]">{m.why}</span>
  {/if}
{:else if show && m.who.length === 1}
  {@const who = m.who[0]!}
  {@const by = `Mark as owned by ${ctx.charName(who)}${ctx.scopeAll ? ` on ${ctx.channel}` : ''}`}
  <Button {...look} class={quiet ? 'w-fit px-0' : 'h-auto min-h-7 w-fit max-w-full py-1 whitespace-normal'} data-own-mark title={quiet ? undefined : `${by}: for one whose game log is gone`} onclick={() => mark(who)}>
    {#if quiet}{by} too{:else}<Check aria-hidden="true" /> I own this <span class="text-muted-foreground text-left font-normal">{by}</span>{/if}
  </Button>
{:else if show && m.who.length}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger class={buttonVariants({ ...look, class: quiet ? 'w-fit px-0' : 'w-fit' })} data-own-mark>
      {#if quiet}Another character owns it too{:else}<Check aria-hidden="true" /> I own this{/if} <ChevronDown class="text-muted-foreground" aria-hidden="true" />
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
