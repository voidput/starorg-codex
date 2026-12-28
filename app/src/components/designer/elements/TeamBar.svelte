<script lang="ts">
  /**
   * One value of a teammate: its label, a bar with its start mark, and always the number. Hull and
   * health take their level's colour, with "!" beside the number; a shield is ten segments in the
   * accent, at every level. Not shared: words over a dashed empty track, never 0 %. A seen change
   * slides (lib/designer/glide.ts). The cap is there at 0 too (out of sight past the start), so a
   * fill that rises from empty takes it along instead of finding it already at the new level.
   */
  import type { TeamValue } from '@/lib/designer/team';
  import { Glide } from '@/lib/designer/glide';
  import ToneMark from './ToneMark.svelte';

  let { v, label = 'full' }: { v: TeamValue; label?: 'full' | 'short' | 'none' } = $props();
  const slides = new Glide();
  const glide = $derived(slides.of(0, v.level));
</script>

<span class="cp-tm-value" data-value={v.id} data-tone={v.tone ?? undefined} data-none={v.level === null || undefined} data-label={label}>
  {#if label !== 'none'}<span class="cp-tm-tag">{label === 'short' ? v.short : v.label}</span>{/if}
  <span class="cp-tm-track">
    {#if v.level !== null && v.id === 'shield'}
      {#each { length: 10 } as _, i (i)}<span class="cp-tm-seg"><span data-glide={glide} style:--cp-level={Math.min(1, Math.max(0, v.level * 10 - i)).toFixed(3)}></span></span>{/each}
    {:else if v.level !== null}<span class="cp-fill cp-tm-fill" data-glide={glide} style:--cp-level={v.level.toFixed(3)}></span><span class="cp-tm-cap" data-glide={glide} style:--cp-level={v.level.toFixed(3)}></span>{/if}
  </span>
  <span class="cp-tm-num">{#if v.tone === 'warn' || v.tone === 'danger'}<ToneMark tone={v.tone} />{/if}{v.level === null && label === 'none' ? 'n/a' : v.text}</span>
</span>
