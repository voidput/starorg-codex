<script lang="ts">
  /**
   * The relay's quiet notices on the Live telemetry page (docs/plans/specs/telemetry-relay.md
   * "Relaunch and a closed game"): "Reconnect to the last room?" after a start or the game's
   * return (Reconnect / Not now; Try again while the relay cannot be reached; Dismiss once a
   * room refused or is not listed; "Join the new room", never the main button, when another room
   * has the name now), and the game-closed clock ("Leaving the room in 7 min." with Stay connected,
   * then "Left the room"). Not a dialog: it never takes the focus and never shows over the game.
   * Only the sentence is announced (role=status). Nothing at all without a question or a clock.
   */
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import { askView, leaveView, relayOn } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { cn } from '@/lib/utils';

  let { class: className = '' }: { class?: string } = $props();

  const st = $derived(relay.status);
  const ask = $derived(relayOn(st) ? askView(st?.ask) : null);
  const leave = $derived(relayOn(st) && !ask ? leaveView(st?.leave) : null);
  const box = {
    info: 'border-info/40 bg-info/5',
    warning: 'border-warning/40 bg-warning/5',
    muted: 'border-border bg-muted/30',
    success: 'border-success/40 bg-success/5',
    destructive: 'border-destructive/40 bg-destructive/5',
  } as const;
</script>

{#if ask}
  <div class={cn('flex max-w-[90ch] flex-wrap items-center gap-x-3 gap-y-1.5 rounded-lg border px-3 py-2 text-[12px]', box[ask.tone], className)} data-relay-ask>
    <div class="grid min-w-0 flex-1 basis-60 gap-0.5" role="status">
      <p class="font-medium">{ask.title}</p>
      <p class="text-muted-foreground">{ask.detail}</p>
    </div>
    <div class="flex flex-wrap gap-2">
      {#each ask.actions as a (a)}
        <Button size="sm" variant={a === ask.primary ? 'default' : a === 'reconnect' ? 'outline' : 'ghost'} disabled={relay.busy} onclick={() => void relay.answer(a)}>{ask.labels[a]}</Button>
      {/each}
    </div>
  </div>
{:else if leave}
  <div class={cn('flex max-w-[90ch] flex-wrap items-center gap-x-3 gap-y-1.5 rounded-lg border px-3 py-2 text-[12px]', box[leave.tone], className)} data-relay-leave>
    <ToneBadge tone={leave.tone} label={leave.label} />
    <p class="min-w-0 flex-1 basis-60" role="status">{leave.sentence}</p>
    {#if leave.stay}<Button size="sm" variant="outline" disabled={relay.busy} onclick={() => void relay.answer('stay_connected')}>Stay connected</Button>{/if}
    {#if st?.leave?.state === 'left'}<Button size="sm" variant="ghost" disabled={relay.busy} onclick={() => void relay.answer('dismiss')}>Dismiss</Button>{/if}
  </div>
{/if}
