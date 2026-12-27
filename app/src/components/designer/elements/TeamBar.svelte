<script lang="ts">
  /**
   * One value of a teammate: its label, a bar with its start mark, and always the number. Hull and
   * health take their level's colour, with "!" beside the number; a shield is ten segments in the
   * accent, at every level. Not shared: words over a dashed empty track, never 0 %.
   */
  import type { TeamValue } from '@/lib/designer/team';
  import ToneMark from './ToneMark.svelte';

  let { v, label = 'full' }: { v: TeamValue; label?: 'full' | 'short' | 'none' } = $props();
</script>

<span class="cp-tm-value" data-value={v.id} data-tone={v.tone ?? undefined} data-none={v.level === null || undefined} data-label={label}>
  {#if label !== 'none'}<span class="cp-tm-tag">{label === 'short' ? v.short : v.label}</span>{/if}
  <span class="cp-tm-track">
    {#if v.level !== null && v.id === 'shield'}
      {#each { length: 10 } as _, i (i)}<span class="cp-tm-seg"><span style:width="{Math.min(1, Math.max(0, v.level * 10 - i)) * 100}%"></span></span>{/each}
    {:else if v.level !== null}<span class="cp-fill cp-tm-fill" style:--cp-level={v.level.toFixed(3)}></span>{/if}
  </span>
  <span class="cp-tm-num">{#if v.tone === 'warn' || v.tone === 'danger'}<ToneMark tone={v.tone} />{/if}{v.level === null && label === 'none' ? 'n/a' : v.text}</span>
</span>
