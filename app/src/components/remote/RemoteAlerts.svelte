<script lang="ts">
  /**
   * Alert banners on the paired page (LAN view; docs/plans/specs/telemetry-lan-view.md): the
   * alerts the PC's rules fired, as they come with the live data (`banners`, lib/remote/view.ts
   * `takeBanners`), each shown for the PC's toast time, a tap closes one. Visual only until
   * the player turns on "Sound on this device" (kept on this device, lib/remote/sound.ts); then
   * the button here is a quick Mute. Volumes and the rest are under "This device".
   * Severity as an icon and a word (as AlertNow), never colour alone. A banner drops in and fades,
   * one closed fades out (180 ms) and the rest move up to their places (transform; lib/motion.ts), none of
   * it under reduce motion.
   */
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import X from '@lucide/svelte/icons/x';
  import type { SoundPrefs } from '@/lib/remote/sound';
  import type { AlertBanner } from '@/lib/remote/view';
  import { cn } from '@/lib/utils';
  import { flip } from 'svelte/animate';
  import { MOTION, easeOut, leave, motionMs, reducedMotion, slide } from '@/lib/motion';

  let { banners, sound, ondismiss, onsound }: { banners: AlertBanner[]; sound: SoundPrefs; ondismiss: (rule: string) => void; onsound: (p: SoundPrefs) => void } = $props();

  const tone: Record<AlertBanner['severity'], string> = {
    info: 'border-info/50 bg-info/10',
    warn: 'border-warning/60 bg-warning/15',
    critical: 'border-destructive/60 bg-destructive/15',
  };
  const label: Record<AlertBanner['severity'], string> = { info: 'Alert', warn: 'Warning', critical: 'Critical alert' };
  const ICON = { info: Info, warn: TriangleAlert, critical: CircleAlert } as const;
  const INK: Record<AlertBanner['severity'], string> = { info: 'text-info', warn: 'text-warning', critical: 'text-destructive' };
  const moveMs = motionMs(MOTION.base, reducedMotion());
</script>

{#if banners.length}
  <div class="grid gap-2 px-2 pt-2" role="status" aria-live="polite" aria-label="Alerts">
    {#each banners as b (b.rule)}
      {const Icon = $derived(ICON[b.severity])}
      <!-- global: the first banner comes with the list itself (alerts arrive after the page is open). -->
      <div class={cn('flex items-center gap-2 rounded-lg border py-1 pr-1 pl-3 text-[15px]', tone[b.severity])} in:slide|global={{ y: -8 }} out:leave|global animate:flip={{ duration: moveMs, easing: easeOut }}>
        <Icon class={cn('size-5 shrink-0', INK[b.severity])} aria-hidden="true" />
        <span class="min-w-0 flex-1"><span class="font-semibold">{label[b.severity]}:</span> {b.text}</span>
        <button type="button" class="press focus-visible:ring-ring/60 inline-flex size-11 shrink-0 items-center justify-center rounded-lg outline-none focus-visible:ring-2" aria-label="Close this alert" onclick={() => ondismiss(b.rule)}>
          <X class="size-5" aria-hidden="true" />
        </button>
      </div>
    {/each}
    <button type="button" class="text-muted-foreground focus-visible:ring-ring/60 inline-flex h-11 w-fit items-center gap-2 rounded-lg px-2 text-[14px] outline-none focus-visible:ring-2" onclick={() => onsound(sound.on ? { ...sound, muted: !sound.muted } : { ...sound, on: true, muted: false })}>
      {#if !sound.on}<VolumeX class="size-5" aria-hidden="true" /> Turn on sound on this device{:else if sound.muted}<VolumeX class="size-5" aria-hidden="true" /> Unmute this device{:else}<Volume2 class="size-5" aria-hidden="true" /> Mute this device{/if}
    </button>
  </div>
{/if}
