<script lang="ts">
  /**
   * The tracked contract's place on StarOrg Lab's map: one key per place, or one for its system
   * (lib/designer/contractMap.ts). Nothing goes to the game: a press opens the browser on this PC.
   * It never names the place: names stay off panels. A paired device says where it works.
   */
  import type { MapEl } from '@/lib/designer/panel';
  import { gridFor } from '@/lib/designer/keys';
  import { NO_MAP_HOST, mapHost, type MapKeys } from '@/lib/designer/contractMap';
  import KeyFace from './KeyFace.svelte';
  import KeyStill from './KeyStill.svelte';
  import '../controls.css';

  let { el, pressable, preview = false, px = 15, wide = 1 }: { el: MapEl; pressable: boolean; preview?: boolean; px?: number; wide?: number } = $props();

  let w = $state(0);
  let h = $state(0);
  const host = mapHost();
  $effect(() => {
    if (!preview) return host?.hold();
  });
  const SAMPLE: MapKeys = { keys: [{ label: 'Open on map', says: '', target: { kind: 'system', system: '' } }], note: null };
  const now = $derived(preview ? SAMPLE : host ? host.now : { keys: [], note: NO_MAP_HOST });
  const keys = $derived(now?.keys ?? []);
  const grid = $derived(gridFor(Math.max(1, keys.length), w, h));
  /** The player's own word stands in for "Open on map" only: a system or one of several places says so. */
  const labelOf = (label: string) => (label === 'Open on map' ? (el.label ?? label) : label);
  const faceOf = (label: string) => ({ look: 'plain' as const, tone: null, label, word: '', icon: 'map-pin' as const });
</script>

<div class="cp-select" role="group" aria-label={el.label ?? 'Contract on the map'} bind:clientWidth={w} bind:clientHeight={h} style:grid-template-rows="minmax(0, 1fr)">
  <div class="cp-choices" style:--cols={grid.cols} style:--rows={grid.rows}>
    {#each keys as k, i (i)}
      <span class="cp-choice">
        {#if pressable && !preview && host}
          <span class="cp-key" data-page data-look="plain">
            <button type="button" class="cp-ab ab-btn" aria-label={labelOf(k.label) === k.label ? k.says : `${labelOf(k.label)}: ${k.says}`} onclick={() => host.open(k.target)}>
              <KeyFace face={faceOf(labelOf(k.label))} {px} {wide} />
            </button>
          </span>
        {:else}
          <KeyStill face={faceOf(labelOf(k.label))} {px} {wide} />
        {/if}
      </span>
    {:else}
      <span class="cp-choice"><KeyStill face={faceOf(el.label ?? 'Open on map')} reason={now?.note ?? ''} {px} {wide} /></span>
    {/each}
  </div>
</div>
