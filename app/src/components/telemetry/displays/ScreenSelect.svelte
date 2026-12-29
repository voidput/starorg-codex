<script lang="ts">
  /**
   * Which cockpit a display shows: the classic pages, yours, ready-made or a pack's; for a paired
   * device (`device`) only what it may open: yours and ready-made. One that is gone stays listed as
   * missing.
   */
  import { tick } from 'svelte';
  import { screenGroups } from '@/lib/designer/screenGroups';
  import { designer } from '@/lib/designer/store.svelte';
  import { cn } from '@/lib/utils';

  let { value, name = null, device = false, ariaLabel, class: className = '', onchange }: { value: string | null; /** Its name when it was picked. */ name?: string | null; device?: boolean; ariaLabel: string; class?: string; onchange: (id: string | null, name: string | null) => void } = $props();

  $effect(() => designer.ensure());
  const groups = $derived(screenGroups(designer.designs, device ? [] : designer.packItems));
  const fromPack = $derived(device && designer.packItems.some((it) => it.ref === value));
  const known = $derived(value === null || groups.some((g) => g.screens.some((s) => s.id === value)));
  /** A pick that was not kept: the list goes back to what holds. */
  async function settle(el: HTMLSelectElement) {
    await tick();
    el.value = value ?? '';
  }
  const nameOf = (id: string) => groups.flatMap((g) => g.screens).find((s) => s.id === id)?.name ?? name;
</script>

<select class={cn('border-input bg-background focus-visible:ring-ring/60 h-8 min-w-0 rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2', className)} aria-label={ariaLabel} value={value ?? ''} onchange={(e) => { const v = e.currentTarget.value || null; onchange(v, v && nameOf(v)); void settle(e.currentTarget); }}>
  {#if !device && value === null}<option value="">Classic pages (no longer offered)</option>{/if}
  {#if !known && value}<option {value}>{fromPack ? `${name ?? 'A cockpit'} (from a pack)` : designer.loaded ? `missing: ${name ?? 'a cockpit'}` : (name ?? 'Reading your cockpits…')}</option>{/if}
  {#each groups as g (g.key)}
    <optgroup label={g.label}>{#each g.screens as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</optgroup>
  {/each}
</select>
