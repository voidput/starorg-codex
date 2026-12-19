<script lang="ts">
  /**
   * The Live telemetry status strip's relay part: the connection state as a pill while the
   * relay switch is on ("Sharing to <room>", or the problem in a few words), and a labelled
   * "Relay settings" button with a gear that opens and closes the page's Relay panel.
   */
  import { untrack } from 'svelte';
  import Radio from '@lucide/svelte/icons/radio';
  import Settings from '@lucide/svelte/icons/settings';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { Button } from '@/components/ui/button';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { indicatorView } from '@/lib/relay';
  import { relay } from '@/lib/stores/relay.svelte';
  import { cn } from '@/lib/utils';

  // Read again when the game link changes (live or not is part of the relay's start conditions);
  // the connection itself comes through the relay event.
  const linkState = $derived(telemetry.link.state);
  $effect(() => {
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

  /** The relay's settings are a panel of this page: the pill opens and closes it. */
  function open() {
    relay.panelOpen = !relay.panelOpen;
  }
</script>

<span class="inline-flex flex-wrap items-center gap-1.5">
  {#if view}
    <span
      class={cn('inline-flex min-h-5 items-center gap-1 rounded-full border px-2 text-[11.5px] font-medium', cls[view.tone])}
      title={view.hint}
    >
      <Radio class="size-3 shrink-0" aria-hidden="true" />
      {view.label}
    </span>
  {/if}
  {#if relay.status}
    <Button size="sm" variant={relay.panelOpen ? 'secondary' : 'outline'} aria-expanded={relay.panelOpen} onclick={open}>
      <Settings aria-hidden="true" />
      {view ? 'Relay settings' : 'Relay: off · settings'}
      <ChevronDown class={cn('transition-transform', relay.panelOpen && 'rotate-180')} aria-hidden="true" />
    </Button>
  {/if}
</span>
