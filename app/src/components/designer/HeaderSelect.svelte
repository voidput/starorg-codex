<script lang="ts">
  /**
   * Which panel is the header row (lib/designer/headers.ts): of all displays (`win` null), or of
   * one display, which may have the same, its own or none. Saved at once; every window follows.
   */
  import { tick } from 'svelte';
  import { toContractError } from '@/lib/contract/client';
  import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
  import { HEADER_ID, defaultHeader, isRow, ownHeader } from '@/lib/designer/headers';
  import { putHeader } from '@/lib/designer/layouts';
  import { designer } from '@/lib/designer/store.svelte';
  import { cn } from '@/lib/utils';

  let { id = undefined, win = null, ariaLabel = undefined, class: className = '' }: { id?: string; win?: string | null; ariaLabel?: string; class?: string } = $props();

  $effect(() => designer.ensure());
  const SAME = ':same';
  const NONE = ':none';
  const value = $derived.by(() => {
    const h = designer.data.headers;
    const v = win === null ? defaultHeader(h) : ownHeader(h, win);
    return v === undefined ? SAME : (v ?? NONE);
  });
  const mine = $derived(Object.entries(designer.data.panels).filter(([, p]) => isRow(p.panel)).map(([id, p]) => ({ id, name: p.panel.name })));
  const ready = Object.entries(BUILTIN_PANELS).filter(([, p]) => isRow(p)).map(([id, p]) => ({ id, name: p.name })).sort((a, b) => Number(b.id === HEADER_ID) - Number(a.id === HEADER_ID));
  const gone = $derived(value !== SAME && value !== NONE && ![...mine, ...ready].some((p) => p.id === value));
  const otherName = $derived(designer.panels[value]?.panel.name ?? null);

  let error = $state<string | null>(null);
  let saving = $state(false);
  async function pick(el: HTMLSelectElement) {
    const v = el.value;
    saving = true;
    error = null;
    try {
      await designer.save(putHeader(designer.data, win, v === SAME ? undefined : v === NONE ? null : v));
    } catch (e) {
      error = toContractError(e).message;
    } finally {
      saving = false;
      // Not kept: the list goes back to what holds.
      await tick();
      el.value = value;
    }
  }
</script>

<span class={cn('grid min-w-0 gap-1', className)}>
  <select {id} class="border-input bg-background focus-visible:ring-ring/60 h-8 w-full min-w-0 rounded-md border px-2 text-[13px] outline-none focus-visible:ring-2 disabled:opacity-60" aria-label={ariaLabel} {value} disabled={saving || !designer.loaded} onchange={(e) => void pick(e.currentTarget)}>
    {#if win !== null}<option value={SAME}>Same as all displays</option>{/if}
    <option value={NONE}>No header row</option>
    {#if gone}<option {value}>{otherName ?? 'missing: a panel that was deleted'}</option>{/if}
    {#if mine.length}<optgroup label="Yours">{#each mine as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</optgroup>{/if}
    <optgroup label="Ready-made">{#each ready as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</optgroup>
  </select>
  {#if error}<span class="text-destructive text-[12px]" role="alert">Not saved: {error}</span>{/if}
</span>
