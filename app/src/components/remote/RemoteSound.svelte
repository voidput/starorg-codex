<script lang="ts">
  /**
   * "Sound on this device" on the paired page's "This device" (LAN view;
   * docs/plans/specs/alert-sounds.md, "Paired devices"): on or off, Mute, Critical only and the
   * volumes, all kept on this device (lib/remote/sound.ts). What each alert plays is chosen on
   * the PC. A browser starts sound only after a tap, so a page loaded with sound on says so until
   * the first one.
   */
  import Volume2 from '@lucide/svelte/icons/volume-2';
  import VolumeX from '@lucide/svelte/icons/volume-x';
  import type { SoundPrefs } from '@/lib/remote/sound';

  let { prefs, waiting, onchange, ontest }: { prefs: SoundPrefs; /** On, but the browser waits for a tap. */ waiting: boolean; onchange: (p: SoundPrefs) => void; ontest: () => void } = $props();

  const VOLUMES = [
    { key: 'volume', label: 'Volume' },
    { key: 'tone_volume', label: 'Tones and own sounds' },
    { key: 'speech_volume', label: 'Spoken callouts' },
  ] as const;
  const button = 'bg-card focus-visible:ring-ring/60 inline-flex h-11 w-fit items-center gap-2 rounded-lg border px-4 text-[15px] font-medium outline-none focus-visible:ring-2 disabled:opacity-50';
</script>

<div class="grid gap-3" data-device-sound>
  <button type="button" class={button} aria-pressed={prefs.on} onclick={() => onchange({ ...prefs, on: !prefs.on })}>
    {#if prefs.on}<Volume2 class="size-5" aria-hidden="true" /> Sound on this device: on{:else}<VolumeX class="size-5" aria-hidden="true" /> Sound on this device: off{/if}
  </button>
  <p class="text-muted-foreground text-[14px]">
    {#if !prefs.on}Alerts show as banners here. With sound on, each new alert also plays its sound here, whatever the PC plays.{:else if waiting}<span role="status">Tap anywhere to start the sound: the browser waits for a tap after the page loads.</span>{:else}Kept on this device. What each alert plays is chosen on the PC.{/if}
  </p>
  {#if prefs.on}
    <div class="flex flex-wrap gap-2">
      <button type="button" class={button} aria-pressed={prefs.muted} onclick={() => onchange({ ...prefs, muted: !prefs.muted })}>Mute: {prefs.muted ? 'on' : 'off'}</button>
      <button type="button" class={button} aria-pressed={prefs.critical_only} onclick={() => onchange({ ...prefs, critical_only: !prefs.critical_only })}>Critical only: {prefs.critical_only ? 'on' : 'off'}</button>
    </div>
    <div class="grid gap-2">
      {#each VOLUMES as v (v.key)}
        <div class="grid grid-cols-[1fr_3.5rem] items-center gap-x-3 text-[15px]">
          <label for="rd-{v.key}">{v.label}</label>
          <span class="mono text-right" aria-hidden="true">{prefs[v.key]}%</span>
          <input
            id="rd-{v.key}"
            type="range"
            class="accent-primary focus-visible:ring-ring/60 col-span-2 h-11 w-full min-w-0 cursor-pointer rounded-md outline-none focus-visible:ring-2"
            min="0"
            max="100"
            step="5"
            value={prefs[v.key]}
            aria-valuetext="{prefs[v.key]} percent"
            oninput={(e) => onchange({ ...prefs, [v.key]: Number(e.currentTarget.value) })}
          />
        </div>
      {/each}
    </div>
    <button type="button" class={button} disabled={prefs.muted} onclick={ontest}>Test sound</button>
  {/if}
</div>
