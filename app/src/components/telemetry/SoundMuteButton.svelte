<script lang="ts">
  /**
   * The quick Mute button for alert sounds (Live telemetry page, display window bar). Shown only
   * while "In app + sound" is chosen. Mute silences sounds only: toasts and the Alerts panel stay.
   * The state is in the label and `aria-pressed`, not only the icon.
   */
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import { Button } from '@/components/ui/button';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  let { touch = false }: { touch?: boolean } = $props();

  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  });

  const on = $derived(telemetryAlerts.view?.settings.notifications === 'in_app_sound');
  const muted = $derived(telemetryAlerts.muted);
</script>

{#if on}
  <Button
    variant={muted ? 'secondary' : 'outline'}
    size="sm"
    class={touch ? 'h-11 min-w-11 px-3' : ''}
    aria-pressed={muted}
    disabled={telemetryAlerts.busy}
    title={muted ? 'Alert sounds are muted; toasts still show. Click to hear them again.' : 'Mute alert sounds (toasts still show)'}
    onclick={() => void telemetryAlerts.toggleMute()}
    data-sound-mute={muted ? 'muted' : 'on'}
  >
    {#if muted}<VolumeX aria-hidden="true" /> Muted{:else}<Volume2 aria-hidden="true" /> Sound on{/if}
  </Button>
{/if}
