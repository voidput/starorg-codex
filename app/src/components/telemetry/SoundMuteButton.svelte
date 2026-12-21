<script lang="ts">
  /**
   * The quick Mute button for alert sounds (Live telemetry page, display window bar). Shown only
   * while "In app + sound" is chosen. Mute silences sounds only: toasts and the Alerts panel stay.
   * The label names what a click does ("Mute sounds" / "Unmute sounds") and the icon shows the
   * state; no `aria-pressed` on top of a changing name (a reader would announce both).
   *
   * In the display window, while it is the one that plays and its audio has not started yet
   * (browsers need a tap first), the button says so: "Tap to turn on sound". The tap starts the
   * audio and changes nothing else.
   */
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import { Button } from '@/components/ui/button';
  import { unlock } from '@/lib/alertSound';
  import { telemetryAlerts } from '@/lib/stores/telemetryAlerts.svelte';

  let { touch = false }: { touch?: boolean } = $props();

  $effect(() => {
    if (!telemetryAlerts.view) void telemetryAlerts.load();
  });

  const on = $derived(telemetryAlerts.view?.settings.notifications === 'in_app_sound');
  const muted = $derived(telemetryAlerts.muted);
  const needsTap = $derived(telemetryAlerts.needsTap);
  // On the display bar: as tall and as large as its Fullscreen and Close (14 px, size-5 icons).
  const box = $derived(touch ? 'h-11 min-w-11 gap-2 rounded-lg px-3 text-[14px]' : '');
  const icon = $derived(touch ? 'size-5' : '');
</script>

{#if on}
  {#if needsTap}
    <Button variant="default" size="sm" class={box} title="This window plays the alert sounds. Browsers start sound only after a tap." onclick={() => unlock()} data-sound-mute="tap">
      <Volume2 class={icon} aria-hidden="true" /> Tap to turn on sound
    </Button>
  {:else}
    <Button
      variant={muted ? 'secondary' : 'outline'}
      size="sm"
      class={[box, muted ? 'border-foreground/40' : ''].join(' ')}
      disabled={telemetryAlerts.busy}
      title={muted ? 'Alert sounds are muted; toasts still show.' : 'Toasts still show while muted.'}
      onclick={() => void telemetryAlerts.toggleMute()}
      data-sound-mute={muted ? 'muted' : 'on'}
    >
      {#if muted}<VolumeX class={icon} aria-hidden="true" /> Unmute sounds{:else}<Volume2 class={icon} aria-hidden="true" /> Mute sounds{/if}
    </Button>
  {/if}
{/if}
