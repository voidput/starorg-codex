<script lang="ts">
  /**
   * The alerts in words as a part of an overlay design (docs/plans/specs/overlay-designer.md): the
   * cards of the preset overlays (at most 3, words from the app's fixed table), drawn in the
   * design's look. Nothing at all while there is no card. The newest is nearest the edge the part
   * stands at.
   */
  import { fade } from 'svelte/transition';
  import { lookToCssVars, type Look } from '@/lib/designer/look';
  import type { Card } from '@/lib/overlay/cards';

  let { cards, look, scale = 1, fromBottom = false, still = false }: { cards: readonly Card[]; look: Look; scale?: number; fromBottom?: boolean; still?: boolean } = $props();

  const style = $derived(Object.entries(lookToCssVars(look, { reducedMotion: still })).map(([k, v]) => `${k}: ${v}`).join('; '));
  const ms = $derived(still ? 0 : 150);
</script>

<div class="oa" data-from={fromBottom ? 'bottom' : 'top'} {style} style:--oa-k={scale}>
  {#each cards as c (c.seq)}
    <div class="oa-card" data-sev={c.severity} data-corner={look.shape.corner} in:fade={{ duration: ms }} out:fade={{ duration: ms }}>
      <svg class="oa-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        {#if c.severity === 'critical'}<path d="M12 3 2.5 20h19L12 3Z" /><path d="M12 10v4" /><path d="M12 17.5v.01" />
        {:else if c.severity === 'warn'}<circle cx="12" cy="12" r="9" /><path d="M12 7.5v5.5" /><path d="M12 16.5v.01" />
        {:else}<circle cx="12" cy="12" r="9" /><path d="M12 11v5.5" /><path d="M12 7.5v.01" />{/if}
      </svg>
      <div class="oa-words">
        <div class="oa-title">{c.title}</div>
        {#if c.text}<div class="oa-text">{c.text}</div>{/if}
      </div>
      {#if c.count > 1}<div class="oa-times">x{c.count}</div>{/if}
    </div>
  {/each}
</div>

<style>
  .oa {
    display: flex;
    flex-direction: column;
    gap: calc(8px * var(--oa-k));
    height: 100%;
    overflow: hidden;
    font-family: var(--look-face);
    color: var(--look-text);
    font-size: calc(17px * var(--oa-k));
    line-height: 1.25;
  }
  .oa[data-from='bottom'] {
    flex-direction: column-reverse;
  }
  .oa-card {
    --t: var(--look-accent);
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: calc(10px * var(--oa-k));
    padding: calc(9px * var(--oa-k)) calc(13px * var(--oa-k));
    background: var(--look-surface);
    border: var(--look-edge-width) solid var(--look-edge);
    border-left: calc(4px * var(--oa-k)) solid var(--t);
    border-radius: var(--look-radius);
  }
  .oa-card[data-corner='square'] {
    border-radius: 0;
  }
  .oa-card[data-corner='cut'] {
    border-radius: 0;
    clip-path: polygon(0 0, 100% 0, 100% calc(100% - 10px), calc(100% - 10px) 100%, 0 100%);
  }
  .oa-card[data-sev='critical'] {
    --t: var(--look-danger);
  }
  .oa-card[data-sev='warn'] {
    --t: var(--look-warn);
  }
  .oa-icon {
    width: calc(26px * var(--oa-k));
    height: calc(26px * var(--oa-k));
    color: var(--t);
  }
  .oa-words {
    min-width: 0;
  }
  .oa-title {
    font-weight: 700;
    text-transform: var(--look-caps);
  }
  .oa-text {
    font-size: 0.86em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .oa-times {
    font-weight: 700;
    color: var(--t);
  }
</style>
