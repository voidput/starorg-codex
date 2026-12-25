<script lang="ts">
  /**
   * `list`: the newest lines of a feed. A pulse signal carries a count only, so each line is a
   * time it went up ("fired at 14:02", "3 more"); a text signal adds a line each time its text
   * changes. Kept while the element is on screen; nothing is stored.
   */
  import type { ListEl } from '@/lib/designer/panel';
  import { isMissing, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';
  import { untrack } from 'svelte';

  let { el, r, wrong = false, now }: { el: ListEl; r: Reading; wrong?: boolean; now: number } = $props();
  type Line = { id: number; text: string };
  let lines = $state.raw<Line[]>([]);
  let last: number | string | null = null;
  let n = 0;
  const key = $derived(r.t === 'pulse' ? r.count : r.t === 'text' ? r.v : null);
  const clock = (ms: number) => {
    const d = new Date(ms);
    return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}:${String(d.getSeconds()).padStart(2, '0')}`;
  };
  $effect(() => {
    const k = key;
    if (k === null) return;
    untrack(() => {
      // The first value seen is where the list starts: nothing before it is invented.
      if (last === null) {
        last = k;
        return;
      }
      if (k === last) return;
      const text = typeof k === 'number' ? (typeof last === 'number' && k - last > 1 ? `${clock(now)} · ${k - last} times` : `${clock(now)}`) : `${clock(now)} · ${k}`;
      last = k;
      lines = [{ id: ++n, text }, ...lines].slice(0, el.rows ?? 4);
    });
  });
</script>

<div class="cp-list">
  {#if wrong || isMissing(r)}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} {wrong} />
  {:else if lines.length === 0}
    <span class="cp-list-empty">Nothing yet</span>
  {:else}
    <ol>
      {#each lines as l (l.id)}<li>{l.text}</li>{/each}
    </ol>
  {/if}
</div>
