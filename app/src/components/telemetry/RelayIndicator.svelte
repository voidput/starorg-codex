<script lang="ts">
  /**
   * The Live telemetry status strip's relay part: the connection state as a pill while sharing
   * or See my team is on ("Sharing to <room>", or the problem in a few words), and a labelled "Relay settings"
   * button with a gear ("· off" while sharing is off) that opens and closes the page's Relay
   * settings drawer (`relay.panelOpen`, RelayDrawer.svelte). Nothing at all in a build without the
 * relay or with its plugin off (`relay.on`).
   */
  import { untrack } from 'svelte';
  import Radio from '@lucide/svelte/icons/radio';
  import Settings from '@lucide/svelte/icons/settings';
  import { Button } from '@/components/ui/button';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { indicatorView } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { cn } from '@/lib/utils';

  /**
   * `id`: the button's (the drawer returns focus to it); `controls`: the drawer's id. `part`: the
   * state pill, the "Relay settings" button, or both (the Live page shows the pill with the other
   * states and the button with the other actions).
   */
  let { id, controls, part = 'all' }: { id: string; controls: string; part?: 'all' | 'pill' | 'button' } = $props();

  // Read again when the game link changes (live or not is part of the relay's start conditions);
  // the connection itself comes through the relay event.
  const linkState = $derived(telemetry.link.state);
  $effect(() => {
    if (part === 'button') return;
    void linkState;
    untrack(() => void relay.load(true));
  });

  const view = $derived(indicatorView(relay.status));
  const cls = {
    success: 'border-success/40 text-success',
    warning: 'border-warning/40 text-warning',
    info: 'border-info/40 text-info',
    muted: 'border-border text-muted-foreground',
    destructive: 'border-destructive/40 text-destructive',
  } as const;
</script>

{#if view && part !== 'button'}
  <span class={cn('inline-flex min-h-5 items-center gap-1 rounded-full border px-2 text-[11.5px] font-medium', cls[view.tone])} title={view.hint}>
    <Radio class="size-3 shrink-0" aria-hidden="true" />
    {view.label}
  </span>
{/if}
{#if relay.on && part !== 'pill'}
  <Button
    {id}
    size="sm"
    variant="outline"
    class={cn(relay.panelOpen && 'border-primary/60 bg-primary/10 text-primary hover:bg-primary/15')}
    aria-expanded={relay.panelOpen}
    aria-controls={controls}
    onclick={() => (relay.panelOpen = !relay.panelOpen)}
  >
    <Settings aria-hidden="true" />
    Relay settings{#if !view}<span class="text-muted-foreground font-normal">{' · off'}</span>{/if}
  </Button>
{/if}
