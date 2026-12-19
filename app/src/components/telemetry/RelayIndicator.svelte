<script lang="ts">
  /**
   * The Live telemetry status strip's relay indicator: only while the relay switch is on.
   * "Sharing to <room>" when connected, else the problem in a few words; a click opens
   * Settings → Experimental → Relay. While the relay is off it is the wizard's entry instead
   * ("Set up relay sharing", or "Change relay setup" once an address and room are saved).
   */
  import { untrack } from 'svelte';
  import Radio from '@lucide/svelte/icons/radio';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { RELAY_SECTION, indicatorView } from '@/lib/relay';
  import { entryLabel } from '@/lib/relaywizard';
  import { relay } from '@/lib/stores/relay.svelte';
  import { app } from '@/lib/stores/app.svelte';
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

  function open() {
    app.settingsSection = RELAY_SECTION;
    app.go('settings');
  }
</script>

{#if view}
  <button
    type="button"
    class={cn('focus-visible:ring-ring/60 inline-flex min-h-5 items-center gap-1 rounded-full border px-2 text-left text-[11.5px] font-medium outline-none hover:underline focus-visible:ring-2', cls[view.tone])}
    title={view.hint}
    aria-label={`${view.label}. ${view.hint} Open the relay settings.`}
    onclick={open}
  >
    <Radio class="size-3 shrink-0" aria-hidden="true" />
    {view.label}
  </button>
{:else if relay.status}
  <button
    type="button"
    class="focus-visible:ring-ring/60 border-border text-muted-foreground hover:text-foreground inline-flex min-h-5 items-center gap-1 rounded-full border border-dashed px-2 text-left text-[11.5px] font-medium outline-none hover:underline focus-visible:ring-2"
    onclick={() => relay.openWizard()}
  >
    <Radio class="size-3 shrink-0" aria-hidden="true" />
    {entryLabel(relay.status)}
  </button>
{/if}
