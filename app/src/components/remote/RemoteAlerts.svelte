<script lang="ts">
  /**
   * Alert banners on the paired page (LAN view; docs/plans/specs/telemetry-lan-view.md): the
   * alerts the PC's rules fired, as they come with the live data (`banners`, lib/remote/view.ts
   * `takeBanners`), each shown for the PC's toast time, a tap closes one. Visual only: no sound
   * unless the player taps "Sound on this device" (browsers start audio only after a tap), and
   * then each new alert's tone and words play here with full volume; the PC's own sounds and
   * settings are unchanged. The sound toggle shows with the banners, and at any time under
   * "This device"; it is off on every new page load.
   */
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import X from '@lucide/svelte/icons/x';
  import type { AlertBanner } from '@/lib/remote/view';
  import { cn } from '@/lib/utils';

  let { banners, sound, ondismiss, onsound }: { banners: AlertBanner[]; sound: boolean; ondismiss: (rule: string) => void; onsound: (on: boolean) => void } = $props();

  const tone: Record<AlertBanner['severity'], string> = {
    info: 'border-info/50 bg-info/10',
    warn: 'border-warning/60 bg-warning/15',
    critical: 'border-destructive/60 bg-destructive/15',
  };
  const label: Record<AlertBanner['severity'], string> = { info: 'Alert', warn: 'Warning', critical: 'Critical alert' };
</script>

{#if banners.length}
  <div class="grid gap-2 px-2 pt-2" role="status" aria-live="polite" aria-label="Alerts">
    {#each banners as b (b.rule)}
      <div class={cn('flex items-center gap-2 rounded-lg border py-1 pr-1 pl-3 text-[15px]', tone[b.severity])}>
        <span class="min-w-0 flex-1"><span class="font-semibold">{label[b.severity]}:</span> {b.text}</span>
        <button type="button" class="focus-visible:ring-ring/60 inline-flex size-11 shrink-0 items-center justify-center rounded-lg outline-none focus-visible:ring-2" aria-label="Close this alert" onclick={() => ondismiss(b.rule)}>
          <X class="size-5" aria-hidden="true" />
        </button>
      </div>
    {/each}
    <button type="button" class="text-muted-foreground focus-visible:ring-ring/60 inline-flex h-11 w-fit items-center gap-2 rounded-lg px-2 text-[14px] outline-none focus-visible:ring-2" aria-pressed={sound} onclick={() => onsound(!sound)}>
      {#if sound}<Volume2 class="size-5" aria-hidden="true" /> Sound on this device: on{:else}<VolumeX class="size-5" aria-hidden="true" /> Sound on this device: off{/if}
    </button>
  </div>
{/if}
